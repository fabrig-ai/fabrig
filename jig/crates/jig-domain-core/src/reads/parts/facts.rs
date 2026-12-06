//! Joined task facts for connector rows and in-process pages (jig/docs/design/domain/engine/peers.md, 5.2).

use super::goal;
use crate::{Core, Limits, documents, reads::Row};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_domain_contract::parts::{
    Descendant, EndedCounts, HoldDecision, LiveGoal, QuestionNeed, RelatedTask, TaskFacts, TaskHold,
};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Queue};

pub(super) fn hold(row: &tasks::TaskRecord) -> Option<TaskHold> {
    match &row.phase {
        tasks::Phase::Held { why, .. } => {
            Some(TaskHold { why: *why, since: row.held_since.unwrap_or(row.phase_since) })
        }
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => None,
    }
}

fn hold_words(phase: &tasks::Phase) -> Option<Box<[u8]>> {
    let source = match phase {
        tasks::Phase::Held { source, .. } => source.as_deref()?,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => {
            return None;
        }
    };
    match source {
        tasks::HoldSource::Account { words, .. } | tasks::HoldSource::Wait { words } => {
            if words.is_empty() {
                None
            } else {
                Some(words.clone())
            }
        }
        tasks::HoldSource::Preparation { .. }
        | tasks::HoldSource::Resource(_)
        | tasks::HoldSource::Effect { .. }
        | tasks::HoldSource::Circle(_) => None,
    }
}

fn related(limits: &Limits, row: &tasks::TaskRecord) -> RelatedTask {
    RelatedTask {
        number: row.number,
        title: documents::chip_title(row, limits.documents.text_bytes.min(256)),
        name: row.name.clone(),
        executor: row.executor(),
        tracked: row.tracked,
        waiting: row.phase == tasks::Phase::Waiting,
        application_delegate: row.application_delegate,
        hold: hold(row),
        ended_at: row.ended_at,
        status: match &row.phase {
            tasks::Phase::Ended(tasks::Ending::Done(_)) => Some(tasks::Status::Done),
            tasks::Phase::Ended(tasks::Ending::Failed { .. }) => Some(tasks::Status::Failed),
            tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) => Some(tasks::Status::Cancelled),
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                None
            }
        },
    }
}

fn lineage(core: &Core, limits: &Limits, project: u32, mut requester: tasks::Party, live: bool) -> List<RelatedTask> {
    let mut ancestors = List::with_capacity(limits.tasks.depth);
    for _ in 0..limits.tasks.depth {
        let tasks::Party::Task(parent) = requester else { break };
        let Some(parent) = core.tasks.task(parent) else { break };
        if parent.project != project || (live && parent.ended_at.is_some()) {
            break;
        }
        ancestors.push(related(limits, parent)).expect("bounded task depth");
        requester = parent.requester;
    }
    ancestors
}

pub(super) fn question(
    core: &Core,
    limits: &Limits,
    line: &documents::TaskLine,
    object: documents::InboxObject,
) -> Option<Box<QuestionNeed>> {
    let documents::InboxObject::Question { message } = object else { return None };
    let ticket = core.tasks.question_ticket(line.chip.number, message)?;
    let sender = core.tasks.task(ticket.asker)?;
    if sender.project != line.project || sender.ended_at.is_some() {
        return None;
    }
    Some(Box::new(QuestionNeed {
        message,
        sender: related(limits, sender),
        requester_chain: lineage(core, limits, sender.project, sender.requester, true),
    }))
}

fn chain_numbers(chain: &List<RelatedTask>) -> Box<[u64]> {
    let mut numbers = List::with_capacity(chain.len());
    for parent in chain {
        numbers.push(parent.number).expect("one number per ancestor");
    }
    numbers.into_boxed()
}

fn place(
    task: u64,
    tracked: Option<u32>,
    executor: tasks::Executor,
    chain: &List<RelatedTask>,
) -> (Option<u64>, Option<u64>) {
    let gathering = tasks::gathering::executor(executor);
    let mut goal = if goal::is_goal(tracked, executor) { Some(task) } else { None };
    let mut milestone = if gathering { Some(task) } else { None };
    for ancestor in chain {
        if tasks::gathering::executor(ancestor.executor) {
            milestone = Some(ancestor.number);
        } else if goal.is_none() && ancestor.tracked.is_some() {
            goal = Some(ancestor.number);
        }
    }
    (goal, milestone)
}

#[expect(clippy::manual_map, reason = "step code does not use Option::map")]
fn name(core: &Core, project: u32, requester: tasks::Party) -> Option<Box<[u8]>> {
    let tasks::Party::Person(person) = requester else { return None };
    match core.people.member_name(project, person) {
        Some(name) => Some(Box::from(name)),
        None => None,
    }
}

fn hold_decision(core: &Core, row: &tasks::TaskRecord) -> Option<HoldDecision> {
    match row.escalation {
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(number), .. } => {
            match core.tasks.task(number) {
                Some(holder) if holder.project == row.project && holder.ended_at.is_none() => {
                    Some(HoldDecision::Task(number))
                }
                Some(_) | None => Some(HoldDecision::OutsideProject),
            }
        }
        tasks::Escalation::Waiting {
            holder: tasks::EscalationHolder::Person(_) | tasks::EscalationHolder::Role { .. },
            ..
        } => Some(HoldDecision::OutsideProject),
        tasks::Escalation::Rejected { .. } => Some(HoldDecision::Rejected),
        tasks::Escalation::Unheld { .. } | tasks::Escalation::Routing { .. } => None,
    }
}

fn descendants(core: &Core, row: &tasks::TaskRecord, limits: &Limits, live_goal: Option<LiveGoal>) -> List<Descendant> {
    let mut facts = List::uncapped();
    let mut pending = Queue::uncapped();
    for &child in &row.delegates {
        pending.push((child, live_goal));
    }
    for _ in 0..limits.tasks.tree_tasks {
        let Some((task, inherited_goal)) = pending.pop() else { break };
        let Some(child) = core.tasks.task(task) else { continue };
        if child.project != row.project || child.ended_at.is_some() {
            continue;
        }
        let hold = hold(child);
        let decision = if hold.is_some() { hold_decision(core, child) } else { None };
        let live_goal = if goal::is_goal(child.tracked, child.executor()) {
            goal::read(core, row.project, task)
        } else {
            inherited_goal
        };
        facts.push(Descendant { task, hold, decision, live_goal }).expect("bounded tree");
        for &child in &child.delegates {
            pending.push((child, live_goal));
        }
    }
    facts
}

fn expense(numbers: tasks::Numbers) -> u64 {
    numbers.spent.checked_add(numbers.spent_below).expect("task accounting fits")
}

/// The caller has checked visibility of the selected owner. Relations stay in its project.
pub(in crate::reads) fn task(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> TaskFacts {
    let mut spent = expense(row.numbers);
    let mut ordered = Map::with_capacity(limits.tasks.delegates);
    for &child in &row.delegates {
        let Some(child) = core.tasks.task(child) else { continue };
        if child.project != row.project {
            continue;
        }
        spent = spent.checked_add(expense(child.numbers)).expect("task accounting fits");
        ordered
            .insert((child.tracked.is_none(), child.tracked.unwrap_or(0), child.number), related(limits, child))
            .expect("bounded live delegates");
    }
    // A tree's lifetime capacity bounds both the live and ended delegate identities.
    let mut delegates = List::uncapped();
    for (_, child) in &ordered {
        delegates.push(child.clone()).expect("bounded tree");
    }
    let requester_chain = lineage(core, limits, row.project, row.requester, false);
    let (goal, milestone) = place(row.number, row.tracked, row.executor(), &requester_chain);
    let live_goal = current_goal(core, row.project, goal);
    let ended = row.ended_delegates;
    TaskFacts {
        work_origin_title: None,
        task: row.number,
        root: Some(row.root),
        executor: row.executor(),
        hold: hold(row),
        hold_words: hold_words(&row.phase),
        requester_name: name(core, row.project, row.requester),
        requester_numbers: chain_numbers(&requester_chain),
        requester_chain,
        question: None,
        goal,
        live_goal,
        milestone,
        concluded_at: match row.concluded() {
            Some(value) => Some(value.at),
            None => None,
        },
        pending: row.waiting_on.clone(),
        delegates,
        delegate_lines: List::with_capacity(0),
        delegates_cut: ended.done != 0 || ended.failed != 0 || ended.cancelled != 0,
        live_delegates: core.tasks.live_delegate_count(row),
        ended: EndedCounts { done: ended.done, failed: ended.failed, cancelled: Some(ended.cancelled) },
        spent,
        descendants: descendants(core, row, limits, live_goal),
    }
}

fn current_goal(core: &Core, project: u32, number: Option<u64>) -> Option<LiveGoal> {
    goal::read(core, project, number?)
}

fn summary(core: &Core, limits: &Limits, row: &tasks::TaskSummary) -> TaskFacts {
    let requester_chain = lineage(core, limits, row.project, row.requester, false);
    let (goal, milestone) = place(row.number, row.tracked, row.executor, &requester_chain);
    let live_goal = current_goal(core, row.project, goal);
    let ended = &row.ended_delegates;
    TaskFacts {
        work_origin_title: None,
        task: row.number,
        root: Some(row.root),
        executor: row.executor,
        hold: None,
        hold_words: None,
        requester_name: name(core, row.project, row.requester),
        requester_numbers: chain_numbers(&requester_chain),
        requester_chain,
        question: None,
        goal,
        live_goal,
        milestone,
        concluded_at: None,
        pending: Box::new([]),
        delegates: List::uncapped(),
        delegate_lines: List::with_capacity(0),
        delegates_cut: true,
        live_delegates: 0,
        ended: EndedCounts { done: ended.done, failed: ended.failed, cancelled: None },
        spent: expense(row.numbers),
        descendants: List::with_capacity(0),
    }
}

pub(in crate::reads) fn retained(core: &Core, limits: &Limits, party: u64, raw: &[Row]) -> Map<u64, TaskFacts> {
    let mut found = Map::uncapped();
    for row in raw {
        let (mut facts, project, tracked) = if let Some(owner) = crate::reads::vocabulary::row_owner(row) {
            if core.people.role(party, owner.project).is_none() || owner.ended_at.is_none() {
                continue;
            }
            (task(core, limits, owner), owner.project, owner.tracked)
        } else if let Some(owner) = &row.summary {
            if core.people.role(party, owner.project).is_none() {
                continue;
            }
            (summary(core, limits, owner), owner.project, owner.tracked)
        } else {
            continue;
        };
        if !row.ancestors.is_empty() {
            facts.requester_numbers.clone_from(&row.ancestors);
        }
        for &parent in &facts.requester_numbers {
            if facts.requester_chain.len() >= limits.tasks.depth {
                break;
            }
            let mut present = false;
            for named in &facts.requester_chain {
                present |= named.number == parent;
            }
            if present {
                continue;
            }
            for held in &row.linked {
                if held.number == parent && held.project == project {
                    facts.requester_chain.push(related(limits, held)).expect("bounded task depth");
                    break;
                }
            }
        }
        (facts.goal, facts.milestone) = place(facts.task, tracked, facts.executor, &facts.requester_chain);
        found.insert(facts.task, facts).expect("bounded owner range");
    }
    found
}

fn kept_delegate(limits: &Limits, project: u32, task: u64, row: &Row) -> Option<RelatedTask> {
    if let Some(owner) = crate::reads::vocabulary::row_owner(row) {
        if owner.project != project || owner.requester != tasks::Party::Task(task) || owner.ended_at.is_none() {
            return None;
        }
        return Some(related(limits, owner));
    }
    let owner = row.summary.as_ref()?;
    if owner.project != project || owner.requester != tasks::Party::Task(task) {
        return None;
    }
    Some(RelatedTask {
        number: owner.number,
        title: documents::chip_from_summary(limits, owner).title,
        name: owner.name.clone(),
        executor: owner.executor,
        tracked: owner.tracked,
        waiting: false,
        application_delegate: false,
        hold: None,
        ended_at: Some(owner.ended_at),
        status: Some(match owner.ending {
            tasks::SummaryEnding::Done => tasks::Status::Done,
            tasks::SummaryEnding::Failed => tasks::Status::Failed,
            tasks::SummaryEnding::Cancelled { .. } => tasks::Status::Cancelled,
        }),
    })
}

/// A live row left the arena while its history page was in flight. Preserve
/// the supplied line, but do not invent any of the missing owner facts.
pub(super) fn from_line(core: &Core, limits: &Limits, line: &documents::TaskLine) -> TaskFacts {
    let requester_chain = lineage(core, limits, line.project, line.requester, false);
    let executor = line.chip.details.executor;
    let (goal, milestone) = place(line.chip.number, line.tracked, executor, &requester_chain);
    let live_goal = current_goal(core, line.project, goal);
    TaskFacts {
        work_origin_title: None,
        task: line.chip.number,
        root: None,
        executor,
        hold: match &line.chip.details.hold {
            Some(held) => Some(TaskHold { why: held.reason, since: line.chip.details.phase_since }),
            None => None,
        },
        hold_words: None,
        requester_name: name(core, line.project, line.requester),
        requester_numbers: chain_numbers(&requester_chain),
        requester_chain,
        question: None,
        goal,
        live_goal,
        milestone,
        concluded_at: None,
        pending: Box::new([]),
        delegates: List::uncapped(),
        delegate_lines: List::with_capacity(0),
        delegates_cut: true,
        live_delegates: line.chip.details.live_delegates,
        ended: EndedCounts {
            done: line.delegates_done,
            failed: line
                .delegates_total
                .saturating_sub(line.delegates_done)
                .saturating_sub(line.chip.details.live_delegates),
            cancelled: None,
        },
        spent: expense(line.budget.numbers),
        descendants: List::with_capacity(0),
    }
}

/// Append only matching rows. The transport is owner-keyed, not presentation ordered.
pub(super) fn ended_delegates(
    core: &Core,
    limits: &Limits,
    party: u64,
    project: u32,
    facts: &mut TaskFacts,
    raw: &[Row],
    mut lines: Option<&mut super::delegate_lines::Ended>,
) -> bool {
    for row in raw {
        let Some(child) = kept_delegate(limits, project, facts.task, row) else { continue };
        if facts.delegates.len() >= limits.tasks.tree_tasks {
            return false;
        }
        if let Some(lines) = lines.as_deref_mut() {
            lines.consider(core, limits, party, &child, row);
        }
        facts.delegates.push(child).expect("bounded tree");
    }
    true
}

pub(super) fn order_delegates(delegates: &mut List<RelatedTask>) {
    let mut ordered = Map::with_capacity(delegates.len());
    for child in core::mem::replace(delegates, List::uncapped()).into_boxed() {
        let (untracked, tracked) =
            if child.ended_at.is_some() { (false, 0) } else { (child.tracked.is_none(), child.tracked.unwrap_or(0)) };
        let key = (child.ended_at.is_some(), Reverse(child.ended_at), untracked, tracked, child.number);
        ordered.insert(key, child).expect("bounded tree");
    }
    for (_, child) in &ordered {
        delegates.push(child.clone()).expect("bounded tree");
    }
}

#[cfg(test)]
mod tests {
    use super::{kept_delegate, related};
    use crate::{
        Record,
        tests::{fixtures, limits, stored_row},
    };
    use alloc::boxed::Box;
    use jig_domain_tasks as tasks;

    #[test]
    fn related_titles_survive_delegate_summary_compaction() {
        const PARENT: u64 = 1;
        const CHILD: u64 = 2;
        const NAME: &[u8] = b"Login fix";
        let limits = limits();
        let mut row = fixtures::ended_report(CHILD, tasks::Party::Task(PARENT));
        row.spec.words = Box::from(b"Fix the login page\nIt fails on Safari".as_slice());
        row.name = Some(Box::from(NAME));
        let mut joined = stored_row(
            Record::Tasks(tasks::Stored::EndedDelegate(tasks::Edge { requester: PARENT, task: CHILD })),
            None,
        );
        joined.summary = Some(Box::new(tasks::TaskSummary::of(&row)));
        let kept = kept_delegate(&limits, row.project, PARENT, &joined).expect("joined delegate summary");
        for fact in [related(&limits, &row), kept] {
            assert_eq!(fact.title, crate::documents::Text { bytes: Box::from(NAME), cut: false });
        }
    }
}
