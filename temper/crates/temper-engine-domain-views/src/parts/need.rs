//! A need's live provenance (temper/docs/design/client/forge/parts.md, 3–4).
use alloc::boxed::Box;
use jig_domain_contract::parts::{RelatedTask, TaskFacts};
use jig_domain_core::documents::TaskLine;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_client_protocol_wire::v1::{ChangeFrom, NeedNode, NeedNodeKind, NeedPart};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;

const PATH_NODES: u32 = 4;

pub(super) fn of(forge: &forge::Domain, line: &TaskLine, facts: &TaskFacts) -> Option<NeedPart> {
    if line.ended_at.is_some() || facts.root.is_none() {
        return None;
    }
    let mut requester = None;
    let mut milestone = None;
    let mut goal = None;
    let mut child = ChangeFrom {
        task: line.chip.number,
        title: title(line.chip.name.as_deref().unwrap_or(&line.chip.title.bytes)),
    };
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
    let path = match path(forge, facts) {
        Some(path) => path,
        None => List::with_capacity(0),
    };
    Some(NeedPart { requester, milestone, goal, path })
}

fn path(forge: &forge::Domain, facts: &TaskFacts) -> Option<List<NeedNode>> {
    let question = facts.question.as_ref()?;
    let mut path = List::with_capacity(PATH_NODES);
    if let Some(row) = forge.change(question.sender.number)
        && let Some(open) = row.questions.open.first()
        && let Some(asker) = relayed_asker(open, &row.repair_tasks, &row.resolution_tasks)
    {
        path.push(asker).ok()?;
    }
    if push_node(forge, &mut path, &question.sender)? {
        return Some(path);
    }
    for parent in &question.requester_chain {
        if push_node(forge, &mut path, parent)? {
            return Some(path);
        }
    }
    None
}

fn push_node(forge: &forge::Domain, path: &mut List<NeedNode>, row: &RelatedTask) -> Option<bool> {
    let task = row.number;
    let kind = if forge.change(task).is_some() {
        NeedNodeKind::Change
    } else if tasks::gathering::executor(row.executor) {
        NeedNodeKind::Milestone
    } else if forge.copy(task).is_some()
        && let Some(held) = forge.holding_context(task)
        && let tasks::Party::Person(_) = held.requester
    {
        NeedNodeKind::Chat
    } else if row.tracked.is_some() {
        NeedNodeKind::Goal
    } else {
        NeedNodeKind::Task
    };
    let chat = kind == NeedNodeKind::Chat;
    path.push(NeedNode { task, kind }).ok()?;
    Some(chat)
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
    ChangeFrom { task: row.number, title: title(row.name.as_deref().unwrap_or(&row.title.bytes)) }
}

fn title(bytes: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(bytes, 256))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
