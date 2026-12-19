//! A need's live provenance.
use alloc::boxed::Box;
use jig_domain_contract::parts::{RelatedTask, TaskFacts};
use jig_domain_core::documents::TaskLine;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_client_protocol_wire::v1::{ChangeFrom, NeedNode, NeedNodeKind, NeedPart};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;

const PATH_NODES: u32 = 4;

pub(super) fn of(
    forge: &forge::Domain,
    line: &TaskLine,
    facts: &TaskFacts,
    card_path: Option<&List<NeedNode>>,
) -> Option<NeedPart> {
    if line.ended_at.is_some() {
        return None;
    }
    make(forge, &line.chip, line.requester, facts, card_path)
}

/// The same part as an Inbox row, from a live person task already admitted as a need.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the card record without callbacks")]
pub fn make(
    forge: &forge::Domain,
    chip: &jig_domain_contract::parts::Chip,
    asked_by: tasks::Party,
    facts: &TaskFacts,
    card_path: Option<&List<NeedNode>>,
) -> Option<NeedPart> {
    if facts.root.is_none() || facts.task != chip.number {
        return None;
    }
    let mut requester = None;
    let mut milestone = None;
    let mut goal = None;
    let mut child = ChangeFrom { task: chip.number, title: title(&chip.title.bytes) };
    for parent in &facts.requester_chain {
        if parent.ended_at.is_some() {
            break;
        }
        let named = name(parent);
        if requester.is_none() {
            requester = Some(named.clone());
        }
        if tasks::gathering::executor(parent.executor) {
            milestone = Some(named.clone());
            goal = Some(child);
        }
        child = named;
    }
    let record = if let tasks::Party::Task(chat) = asked_by { forge.chat_card(chat, chip.number) } else { None };
    let card = match record {
        Some(row) => Some(forge::parts::need_card(row)),
        None => None,
    };
    let path = if record.is_some() { card_path.cloned() } else { path(forge, facts) };
    let path = match path {
        Some(path) => path,
        None => List::with_capacity(0),
    };
    Some(NeedPart { requester, milestone, goal, path, card })
}

fn path(forge: &forge::Domain, facts: &TaskFacts) -> Option<List<NeedNode>> {
    let question = facts.question.as_ref()?;
    let mut path = starting_at(forge, question.sender.number);
    let sender = &question.sender;
    let kind = node_kind(forge, sender.number, sender.executor, sender.tracked.is_some());
    let chat = kind == NeedNodeKind::Chat;
    path.push(NeedNode { task: sender.number, kind }).ok()?;
    if chat {
        return Some(path);
    }
    for row in &question.requester_chain {
        let kind = node_kind(forge, row.number, row.executor, row.tracked.is_some());
        let chat = kind == NeedNodeKind::Chat;
        path.push(NeedNode { task: row.number, kind }).ok()?;
        if chat {
            return Some(path);
        }
    }
    None
}

/// The source of a card is the question's asker, not the card's requester.
#[must_use]
pub fn card_path(forge: &forge::Domain, chat: u64, source: &tasks::RunContext) -> Option<List<NeedNode>> {
    let mut path = starting_at(forge, source.task);
    let kind = node_kind(forge, source.task, source.executor, source.tracked.is_some());
    path.push(NeedNode { task: source.task, kind }).ok()?;
    if source.task == chat {
        return Some(path);
    }
    for row in &source.lineage {
        let nearest_goal = if let Some(goal) = &source.goal { goal.task == row.task } else { false };
        let is_goal =
            nearest_goal || if let Some(task) = forge.task_context(row.task) { task.tracked.is_some() } else { false };
        let kind = node_kind(forge, row.task, row.executor, is_goal);
        path.push(NeedNode { task: row.task, kind }).ok()?;
        if row.task == chat {
            return Some(path);
        }
    }
    None
}

fn starting_at(forge: &forge::Domain, asker: u64) -> List<NeedNode> {
    let mut path = List::with_capacity(PATH_NODES);
    if let Some(row) = forge.change(asker)
        && let Some(open) = row.questions.open.first()
        && let Some(asker) = relayed_asker(open, &row.repair_tasks, &row.resolution_tasks)
    {
        path.push(asker).expect("one relayed asker");
    }
    path
}

fn node_kind(forge: &forge::Domain, task: u64, executor: tasks::Executor, tracked: bool) -> NeedNodeKind {
    if forge.change(task).is_some() {
        NeedNodeKind::Change
    } else if tasks::gathering::executor(executor) {
        NeedNodeKind::Milestone
    } else if forge.copy(task).is_some()
        && let Some(held) = forge.holding_context(task)
        && let tasks::Party::Person(_) = held.requester
    {
        NeedNodeKind::Chat
    } else if tracked {
        NeedNodeKind::Goal
    } else {
        NeedNodeKind::Task
    }
}

fn relayed_asker(open: &change::Open, repairs: &[u64], resolutions: &[u64]) -> Option<NeedNode> {
    if open.stands != change::Stands::Asked || open.person.is_some() {
        return None;
    }
    let task = open.asker;
    // Only the producer, a repair or a resolution may enter the relay. The
    // change keeps its repair and resolution task numbers even after replacement.
    let kind = if repairs.contains(&task) {
        NeedNodeKind::Repair
    } else if resolutions.contains(&task) {
        NeedNodeKind::Resolution
    } else {
        NeedNodeKind::Build
    };
    Some(NeedNode { task, kind })
}

fn name(row: &RelatedTask) -> ChangeFrom {
    ChangeFrom { task: row.number, title: title(&row.title.bytes) }
}

fn title(bytes: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(bytes, 256))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::attention::chat_tests::{PRODUCING, PROJECT, changes, chat_facts};
    use jig_domain_contract::parts::Text;
    use temper_client_protocol_wire::v1::NeedPart;

    const GATHERING: tasks::Executor =
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
    const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
    const MILESTONE: u64 = 7;
    const GOAL: u64 = 8;
    const ASKED: u64 = 1; // The task the chat fixture's need part describes.

    fn above(number: u64, title: &[u8], executor: tasks::Executor, ended: bool) -> RelatedTask {
        RelatedTask {
            number,
            title: Text { bytes: title.into(), cut: false },
            executor,
            tracked: None,
            waiting: false,
            application_delegate: false,
            hold: None,
            ended_at: ended.then_some(skein_lib::Wall::from_nanos(5)),
            status: None,
        }
    }

    fn from(task: u64, title: &[u8]) -> ChangeFrom {
        ChangeFrom { task, title: title.into() }
    }

    fn part(requester: Option<ChangeFrom>, milestone: Option<ChangeFrom>, goal: Option<ChangeFrom>) -> NeedPart {
        NeedPart { requester, milestone, goal, path: List::with_capacity(0), card: None }
    }

    #[test]
    fn a_need_names_its_requester_and_the_goal_and_milestone_above_it() {
        const BOUND: usize = 256; // The next two-byte character straddles the bound.
        let (row, facts) = chat_facts();
        let forge = changes(PROJECT, PRODUCING, PRODUCING);
        let asked = row.chip.title.bytes.clone();
        let kept = "a".repeat(BOUND - 1);
        let long = format!("{kept}é").into_bytes();
        let rows: [(&str, Box<[RelatedTask]>, NeedPart); 6] = [
            ("nothing above", Box::new([]), part(None, None, None)),
            (
                "a delegate of a goal in a milestone",
                Box::new([
                    above(GOAL, b"Ship the store", AGENT, false),
                    above(MILESTONE, b"Store shape", GATHERING, false),
                ]),
                part(
                    Some(from(GOAL, b"Ship the store")),
                    Some(from(MILESTONE, b"Store shape")),
                    Some(from(GOAL, b"Ship the store")),
                ),
            ),
            (
                "a goal in a milestone",
                Box::new([above(MILESTONE, b"Store shape", GATHERING, false)]),
                part(
                    Some(from(MILESTONE, b"Store shape")),
                    Some(from(MILESTONE, b"Store shape")),
                    Some(from(ASKED, &asked)),
                ),
            ),
            (
                "a delegate of a goal in no milestone",
                Box::new([above(GOAL, b"Ship the store", AGENT, false)]),
                part(Some(from(GOAL, b"Ship the store")), None, None),
            ),
            (
                "an ended requester ends the names",
                Box::new([
                    above(GOAL, b"Ship the store", AGENT, true),
                    above(MILESTONE, b"Store shape", GATHERING, false),
                ]),
                part(None, None, None),
            ),
            (
                "a title the bound would split",
                Box::new([above(GOAL, &long, AGENT, false), above(MILESTONE, b"Store shape", GATHERING, false)]),
                part(
                    Some(from(GOAL, kept.as_bytes())),
                    Some(from(MILESTONE, b"Store shape")),
                    Some(from(GOAL, kept.as_bytes())),
                ),
            ),
        ];
        for (story, chain, expected) in rows {
            let mut facts = facts.clone();
            facts.requester_chain = List::from_boxed(chain);
            let made = make(&forge, &row.chip, row.requester, &facts, None);
            assert_eq!(made, Some(expected), "{story}");
            assert_eq!(of(&forge, &row, &facts, None), made, "{story}: a task query makes the inbox's part");
        }
    }

    #[test]
    fn a_relayed_asker_keeps_its_repair_or_resolution_kind() {
        const REPAIR: u64 = 10;
        const RESOLUTION: u64 = 11;
        for (task, kind) in [(REPAIR, NeedNodeKind::Repair), (RESOLUTION, NeedNodeKind::Resolution)] {
            let open = change::Open {
                asker: task,
                number: 12,
                line: b"Which?".as_slice().into(),
                words: b"Which?".as_slice().into(),
                stands: change::Stands::Asked,
                person: None,
            };
            assert_eq!(relayed_asker(&open, &[REPAIR], &[RESOLUTION]), Some(NeedNode { task, kind }));
        }
    }

    #[test]
    fn a_title_stops_before_a_character_the_bound_would_split() {
        const BOUND: usize = 256;
        let prefix = "a".repeat(BOUND - 1); // The next two-byte character straddles the bound.
        let words = format!("{prefix}é\nThe body is not the title.");
        assert_eq!(title(words.as_bytes()).as_ref(), prefix.as_bytes());
        assert_eq!(title(b"Short").as_ref(), b"Short");
    }
}
