//! Parked tasks and the wakes that can still move them (jig/docs/design/domain/tasks/stuck.md, 2–6).
use crate::domain::record;
use crate::questions::holdings::pace;
use crate::{
    Active, Domain, EndedBy, EscalationHolder, Executor, Limits, Party, Phase, ProposalState, Request, ResultsWake,
    SubscriptionKind, TaskRecord,
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Map, Queue, Set, Wall};

#[derive(Hash, Debug)]
struct LeftAlone {
    order: u64,
    visited: Box<[u64]>,
    paced_through: Option<Wall>,
}

/// The reverse index contains only the bounded prefixes that left a task idle.
#[derive(Hash, Debug)]
pub(crate) struct Index {
    left: Map<u64, LeftAlone>,
    readers: Map<(u64, u64, u64), ()>, // (visited, order left alone, reader)
    dirty: Set<(u64, u64)>,
    persons: Set<u64>,
    marked: Set<u64>,
    order: u64,
    queued: bool,
}

impl Index {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            left: Map::with_capacity(limits.tasks),
            readers: Map::uncapped(),
            dirty: Set::with_capacity(limits.tasks),
            persons: Set::with_capacity(limits.tasks),
            marked: Set::with_capacity(limits.tasks),
            order: 0,
            queued: false,
        }
    }

    fn next_order(&mut self) -> u64 {
        self.order = self.order.checked_add(1).expect("parked order fits");
        self.order
    }

    fn remove(&mut self, task: u64) -> Option<u64> {
        let left = self.left.remove(&task)?;
        self.dirty.remove(&(left.order, task));
        for visited in left.visited {
            assert!(self.readers.remove(&(visited, left.order, task)).is_some(), "walk indexed at every visit");
        }
        Some(left.order)
    }

    fn keep(&mut self, task: u64, walk: Walk) {
        let order = match self.remove(task) {
            Some(order) => order,
            None => self.next_order(),
        };
        for visited in &walk.visited {
            self.readers.insert((*visited, order, task), ()).expect("one index entry per visit");
        }
        self.left
            .insert(task, LeftAlone { order, visited: walk.visited.into_boxed(), paced_through: None })
            .expect("one walk per live task");
    }

    fn changed(&mut self, task: u64, include_task: bool) {
        if self.readers.is_empty() {
            return;
        }
        for (&(_, order, reader), ()) in self.readers.range((task, 0, 0)..=(task, u64::MAX, u64::MAX)) {
            if reader != task || include_task {
                self.dirty.insert((order, reader)).expect("one review per left-alone task");
            }
        }
    }
}

/// Person delegates are live party entries even if the requester doesn't wake
/// on delegate results. Keep their kind without reading an extra task in a walk.
pub(crate) fn index_executor(domain: &mut Domain, number: u64, executor: Executor) {
    match executor {
        Executor::Person(_) => {
            domain.stuck.persons.insert(number).expect("one place per live person task");
        }
        Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => {
            domain.stuck.persons.remove(&number);
        }
    }
}

/// The walk selects a marked delegate without loading an unvisited task.
pub(crate) fn index_mark(domain: &mut Domain, number: u64, marked: bool) {
    if marked {
        domain.stuck.marked.insert(number).expect("one mark per live task");
    } else {
        domain.stuck.marked.remove(&number);
    }
}

/// Publication compares only what a walk can read. Its own root is also indexed.
pub(crate) fn refresh(domain: &mut Domain, number: u64) {
    let id = *domain.names.get(&number).expect("published name");
    let task = domain.tasks.get(id).expect("published task");
    let row = &task.record;
    let executor = row.executor();
    let executor_changed = match task.published.as_deref() {
        Some(old) => old.executor() != executor,
        None => true,
    };
    let mark_changed = match task.published.as_deref() {
        Some(old) => old.wake_mark != row.wake_mark,
        None => row.wake_mark,
    };
    if mark_changed {
        match row.requester {
            // A newly marked delegate may not have been visited by the previous walk.
            Party::Task(requester) => domain.stuck.changed(requester, true),
            Party::Person(_) | Party::Deployment { .. } => {}
        }
    }
    let wake_mark = row.wake_mark;
    // With no retained walk, only the delegate indexes can need updating.
    if domain.stuck.left.is_empty() {
        if executor_changed {
            index_executor(domain, number, executor);
        }
        if mark_changed {
            index_mark(domain, number, wake_mark);
        }
        return;
    }
    let (changed, idle_before) = match task.published.as_deref() {
        None => (true, false),
        Some(old) => (
            old.phase != row.phase
                || executor_changed
                || old.questions != row.questions
                || old.question_lines != row.question_lines
                || old.subscriptions != row.subscriptions
                || old.delegates != row.delegates
                || old.wake != row.wake
                || old.proposal != row.proposal
                || old.waiting_on.is_empty() != row.waiting_on.is_empty()
                || old.flags != row.flags
                || old.settings.task != row.settings.task
                || old.requester != row.requester
                || old.asked_requester != row.asked_requester,
            old.phase == Phase::Active(Active::Idle),
        ),
    };
    if changed {
        if domain.stuck.left.contains_key(&number) && !candidate(domain, row) {
            domain.stuck.remove(number);
        }
        // A task that just parked already took its own judgment.
        domain.stuck.changed(number, idle_before);
    }
    if executor_changed {
        index_executor(domain, number, executor);
    }
    if mark_changed {
        index_mark(domain, number, wake_mark);
    }
}

pub(crate) fn ended(domain: &mut Domain, task: u64) {
    domain.stuck.remove(task);
    domain.stuck.persons.remove(&task);
    domain.stuck.marked.remove(&task);
    domain.stuck.changed(task, false);
}

/// A dead deferral can make an idle holder eligible without any retained walk.
pub(crate) fn deferral_ended(domain: &mut Domain, task: u64, paced_through: Option<Wall>) -> bool {
    let Some(row) = record(domain, task) else { return false };
    if !candidate(domain, row) {
        return false;
    }
    if !domain.stuck.left.contains_key(&task) {
        let order = domain.stuck.next_order();
        domain
            .stuck
            .left
            .insert(task, LeftAlone { order, visited: Box::new([]), paced_through: None })
            .expect("one walk per live task");
    }
    let left = domain.stuck.left.get_mut(&task).expect("holder remembered");
    if let Some(through) = paced_through {
        left.paced_through = Some(through);
    }
    domain.stuck.dirty.insert((left.order, task)).expect("one review per left-alone task");
    true
}

/// Wait until the change's own notices and result have been routed, so an
/// ordinary wake wins over a stuck wake.
pub(crate) fn request_review(domain: &mut Domain, out: &mut Queue<Request>) {
    if !domain.stuck.queued && !domain.stuck.dirty.is_empty() {
        domain.stuck.queued = true;
        out.push(Request::RecheckStuck);
    }
}

pub(crate) fn restored(domain: &mut Domain, limits: &Limits) {
    let mut parked = Set::with_capacity(limits.tasks);
    for (&number, _) in &domain.names {
        let row = record(domain, number).expect("restored name");
        if candidate(domain, row) {
            parked.insert((row.phase_since, number)).expect("one review per restored candidate");
        }
    }
    for &(_, task) in &parked {
        let order = domain.stuck.next_order();
        domain.stuck.dirty.insert((order, task)).expect("one review per restored candidate");
    }
}

pub(crate) fn review(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.stuck.queued = false;
    for _ in 0..env.limits.tasks {
        let Some((_, task)) = domain.stuck.dirty.pop_first() else { break };
        if record(domain, task).is_none() {
            continue;
        }
        let paced = match domain.stuck.left.get(&task) {
            Some(left) => left.paced_through,
            None => None,
        };
        let through = paced.unwrap_or(env.wall).max(env.wall);
        let early = park(domain, env, task);
        if (early || paced.is_some()) && pace::while_idle(domain, &env.limits, task, through, early, out) {
            // A subsequent judgment sees the numbered entries and their activation.
            break;
        }
    }
}

fn candidate(domain: &Domain, row: &TaskRecord) -> bool {
    row.phase == Phase::Active(Active::Idle) && pace::eligible(domain, row) && pace::can_remind_at_park(domain, row)
}

/// An idle park is judged before its changes can cause other walks to run.
/// Returns whether the question's early reminder is due at this judgment.
pub(crate) fn park(domain: &mut Domain, env: &Env<Limits>, task: u64) -> bool {
    let row = record(domain, task).expect("park names live task");
    if !candidate(domain, row) {
        domain.stuck.remove(task);
        return false;
    }
    let walk = walk(domain, row, env.limits.tree_tasks);
    if walk.live {
        domain.stuck.keep(task, walk);
        return false;
    }
    domain.stuck.remove(task);
    true
}

struct Walk {
    live: bool,
    seen: Set<u64>,
    visited: List<u64>,
}

impl Walk {
    // False means the next new vertex would exceed the bound, not that it is dead.
    fn add(&mut self, task: u64) -> bool {
        if self.seen.contains(&task) {
            return true;
        }
        if self.visited.push(task).is_err() {
            return false;
        }
        self.seen.insert(task).expect("one seen entry per visit");
        true
    }
}

fn walk(domain: &Domain, root: &TaskRecord, limit: u32) -> Walk {
    let mut walk = Walk { live: true, seen: Set::with_capacity(limit), visited: List::with_capacity(limit) };
    if !walk.add(root.number) || live_wake(domain, root, &mut walk) {
        return walk;
    }
    for at in 1..limit {
        let Some(&task) = walk.visited.get(at) else { break };
        let Some(row) = record(domain, task) else { continue };
        match row.phase {
            Phase::Ended(_) => continue,
            Phase::Waiting
            | Phase::Held { .. }
            | Phase::Closing(_)
            | Phase::Active(
                Active::Due
                | Active::Preparing
                | Active::Claimed { .. }
                | Active::Running { .. }
                | Active::BackingOff { .. },
            ) => return walk,
            Phase::Active(Active::Idle) => {}
        }
        if independent(row) {
            return walk;
        }
        let live = match row.executor() {
            Executor::Job { .. } | Executor::Person(_) => true,
            Executor::Procedure { .. } => row.questions.is_empty() || question_wakes(row, &mut walk),
            Executor::Agent { .. } => live_wake(domain, row, &mut walk),
        };
        if live {
            return walk;
        }
    }
    walk.live = false;
    walk
}

fn independent(row: &TaskRecord) -> bool {
    // Dependencies have their own bounds. A question to its requester, on the
    // other hand, is an edge even when it also keeps the asker from claiming.
    row.flags.conversation
        || !row.waiting_on.is_empty()
        || match row.flags.ended_by {
            EndedBy::Requester | EndedBy::Standing => true,
            EndedBy::Result | EndedBy::Closer(_) => false,
        }
}

fn question_task(credit: &crate::QuestionCredit) -> Option<u64> {
    match &credit.offer {
        Some(offer) => match offer.holder {
            EscalationHolder::Task(task) => Some(task),
            EscalationHolder::Person(_) | EscalationHolder::Role { .. } => None,
        },
        None => match credit.answerer {
            Party::Task(task) => Some(task),
            Party::Person(_) | Party::Deployment { .. } => None,
        },
    }
}

fn question_wakes(row: &TaskRecord, walk: &mut Walk) -> bool {
    let mut ordered = Map::with_capacity(u32::try_from(row.questions.len()).expect("bounded credits"));
    for credit in &row.questions {
        let Some(task) = question_task(credit) else { return true };
        ordered.insert(credit.number, task).expect("one edge per credit");
    }
    for (_, task) in &ordered {
        if !walk.add(*task) {
            return true;
        }
    }
    false
}

fn live_wake(domain: &Domain, row: &TaskRecord, walk: &mut Walk) -> bool {
    if let Some(proposal) = &row.proposal {
        match proposal.state {
            ProposalState::Pending { .. } => return true,
            ProposalState::Accepted { .. } | ProposalState::Rejected { .. } | ProposalState::Withdrawn => {}
        }
    }
    if question_wakes(row, walk) {
        return true;
    }
    for subscription in &row.subscriptions {
        match subscription.kind {
            SubscriptionKind::Timer { .. } => return true,
            SubscriptionKind::Task { target, .. } => {
                if domain.names.contains_key(&target) && !walk.add(target) {
                    return true;
                }
            }
            SubscriptionKind::Topic { .. } => {}
        }
    }
    for child in &row.delegates {
        if domain.stuck.persons.contains(child) {
            return true;
        }
    }
    let mut ordered = Set::with_capacity(u32::try_from(row.delegates.len()).expect("bounded delegates"));
    for &child in &row.delegates {
        let selected = match row.wake.results {
            ResultsWake::Never => false,
            ResultsWake::Each => true,
            ResultsWake::LastOrFailure => row.delegates.len() == 1,
        };
        if selected || domain.stuck.marked.contains(&child) {
            ordered.insert(child).expect("one edge per delegate");
        }
    }
    for &child in &ordered {
        if !walk.add(child) {
            return true;
        }
    }
    false
}
