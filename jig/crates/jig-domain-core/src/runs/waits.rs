//! Task waits and their readings (jig/docs/design/domain/engine/waits.md, 4).
pub use jig_domain_core_vocabulary::runs::waits::*;

pub(crate) mod alarm;
mod own;
pub(crate) use own::received;
pub(crate) mod reports;

pub(crate) use reports::report;

use crate::{
    AtBound, Bound, Core, Limits, Nearest, Reported, Wait, WaitKind, WaitObject, Waits,
    documents::{OrdinaryDelegates, PhaseCounts},
};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Token, Wall};

/// Memory-only procedure reports and bound alarms (`jig/docs/design/domain/engine/state.md`, section 2).
#[derive(Hash, Debug)]
pub(crate) struct State {
    reported: Map<u64, Box<[Reported]>>,
    alarms: alarm::Alarms,
}

impl State {
    pub(crate) fn new(tasks: u32) -> Self {
        Self { reported: Map::with_capacity(tasks), alarms: alarm::Alarms::new(tasks) }
    }

    fn report(&self, task: u64) -> Option<&[Reported]> {
        Some(self.reported.get(&task)?)
    }

    fn keep_report(&mut self, task: u64, report: Box<[Reported]>) {
        drop(self.reported.insert(task, report).expect("bounded by live tasks"));
    }

    pub(crate) fn discard_report(&mut self, task: u64) -> bool {
        self.reported.remove(&task).is_some()
    }

    pub(crate) fn alarms(&self) -> &alarm::Alarms {
        &self.alarms
    }

    pub(crate) fn alarms_mut(&mut self) -> &mut alarm::Alarms {
        &mut self.alarms
    }

    #[cfg(test)]
    pub(crate) fn reports(&self) -> &Map<u64, Box<[Reported]>> {
        &self.reported
    }
}

pub(crate) const STARTUP_KINDS: [WaitKind; 8] = [
    WaitKind::Party,
    WaitKind::Question,
    WaitKind::Dependency,
    WaitKind::Resource,
    WaitKind::Account,
    WaitKind::Host,
    WaitKind::Delegate,
    WaitKind::News,
];

impl Core {
    /// A kind's floor, none until it is set (jig/docs/design/domain/engine/waits.md, 7).
    #[must_use]
    pub fn wait_floor(&self, kind: WaitKind) -> Option<Wall> {
        if let Some(at) = self.counters.deployment.wait_floor(kind) {
            return Some(at);
        }
        if STARTUP_KINDS.contains(&kind) { self.start_floor_time() } else { None }
    }

    /// Keep a kind's first floor and dirty the deployment header for this decision.
    /// A procedure's report calls this only after admission, using the time the core
    /// keeps the report, not the reported wait's since.
    pub fn set_wait_floor(&mut self, kind: WaitKind, at: Wall) {
        if self.counters.deployment.set_wait_floor(kind, at) {
            self.counters.header = crate::numbers::Header::Dirty;
        }
    }

    fn wait_since(&self, kind: WaitKind, fact: Wall) -> Wall {
        fact.max(self.wait_floor(kind).unwrap_or(fact))
    }

    /// Bound of this asker's question or party wait, if it has one.
    pub(crate) fn deferral_bound(&self, asker: u64, question: u64) -> Option<Wall> {
        own::deferral_bound(self, self.config.wait_limits(), asker, question)
    }

    /// A live task's waits. An unknown or ended task has none.
    #[must_use]
    pub fn waits(&self, task: u64) -> Waits {
        let Some(row) = self.tasks.task(task) else { return empty() };
        read(self, self.config.wait_limits(), row).waits
    }

    /// A task's own records for the quiet-point check, including those beyond document lines.
    #[must_use]
    pub fn inspection_wait_records(&self, row: &tasks::TaskRecord) -> Box<[Wait]> {
        self.own_waits(row, activity(self, row), true).into_boxed()
    }

    /// The same wait objects and clocks without a projection of who would hear about a hold.
    #[must_use]
    pub fn inspection_wait_facts(&self, row: &tasks::TaskRecord) -> Box<[Wait]> {
        self.own_waits(row, activity(self, row), false).into_boxed()
    }

    fn own_waits(
        &self,
        row: &tasks::TaskRecord,
        (working, parked): (bool, Option<Wall>),
        address: bool,
    ) -> own::Records {
        let limits = self.config.wait_limits();
        let mut own = if address { own::Own::new() } else { own::Own::unaddressed() };
        for fact in &own::party_entries(self, limits, row) {
            own.party(self, limits, row, fact);
        }
        own.finish(self, limits, row, working, parked, due_wait(self, row));
        own.into_records()
    }

    /// The compatibility summary of the waits in a live subtree.
    #[must_use]
    pub fn waits_on(&self, limits: &Limits, task: u64) -> WaitsOn {
        let Some(row) = self.tasks.task(task) else { return WaitsOn::Nothing };
        from_row(self, limits, row)
    }
}

/// Proposals that wait directly at policy have no further holder.
pub(crate) fn policy_proposal_timing(core: &Core, limits: &Limits, since: Wall) -> (Wall, Bound) {
    own::proposal_clock(core, limits, since, AtBound::Overdue)
}

/// The inbox link can name an addressee, rather than the owner of the wait.
pub(crate) fn inbox_timing(core: &Core, limits: &Limits, fact: people::Entry) -> (Wall, Option<Bound>) {
    if let people::EntryKind::Proposal { proposer: people::Proposer::Party(_), .. } = fact.kind {
        let (since, bound) = policy_proposal_timing(core, limits, fact.at);
        return (since, Some(bound));
    }
    if let Some(row) = core.tasks.task(fact.task)
        && let Some(wait) = own::inbox_wait(core, limits, row, fact)
    {
        return (wait.since, Some(wait.bound));
    }
    (fact.at, None)
}

pub(crate) fn from_row(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> WaitsOn {
    read(core, limits, row).on
}

pub(crate) struct Projection {
    pub(crate) waits: Waits,
    pub(crate) on: WaitsOn,
    pub(crate) phases: PhaseCounts,
    pub(crate) due_wait: Option<crate::documents::TaskRunWait>,
}

fn empty() -> Waits {
    Waits { first: None, nearest: None, own: List::with_capacity(0), count: 0 }
}

pub(crate) fn read(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> Projection {
    project(core, limits, row, None)
}

pub(crate) fn read_line(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> (Projection, OrdinaryDelegates) {
    let mut counts = row.ordinary_ended_delegates().ordinary_delegates();
    let projection = project(core, limits, row, Some(&mut counts));
    (projection, counts)
}

struct Tree {
    phases: PhaseCounts,
    oldest: Option<(people::Entry, u64)>,
    entries: u32,
}

impl Tree {
    fn visit(&mut self, row: &tasks::TaskRecord, entries: &List<people::Entry>) {
        crate::documents::task_tree::count_phase(&mut self.phases, &row.phase);
        for &entry in entries {
            self.entries = self.entries.saturating_add(1);
            let earlier = match self.oldest {
                Some((previous, _)) => (entry.at, entry.task) < (previous.at, previous.task),
                None => true,
            };
            if earlier {
                self.oldest = Some((entry, row.number));
            }
        }
    }

    /// Walk each direct delegate's branch once, sharing the line's tree bound.
    /// A branch's party entries contribute both to the line and to the delegate's own summary.
    fn below(
        &mut self,
        core: &Core,
        limits: &Limits,
        row: &tasks::TaskRecord,
        mut tally: Option<&mut OrdinaryDelegates>,
    ) {
        let mut pending = List::with_capacity(limits.tasks.tree_tasks);
        let mut remaining = limits.tasks.tree_tasks.saturating_sub(1);
        for &number in &row.delegates {
            if remaining == 0 {
                break;
            }
            let mut party = false;
            pending.push(number).expect("direct delegate within tree_tasks");
            let budget = remaining;
            for _ in 0..budget {
                let Some(index) = pending.len().checked_sub(1) else { break };
                let candidate = *pending.get(index).expect("pending live task");
                pending.truncate(index);
                remaining = remaining.saturating_sub(1);
                let Some(candidate) = core.tasks.task(candidate) else { continue };
                let entries = own::party_entries(core, limits, candidate);
                party |= !entries.is_empty();
                self.visit(candidate, &entries);
                for delegate in candidate.delegates.iter().rev() {
                    pending.push(*delegate).expect("live subtree within tree_tasks");
                }
            }
            if let Some(counts) = tally.as_deref_mut()
                && let Some(delegate) = core.tasks.task(number)
                && !delegate.is_closer()
            {
                count_ordinary(core, counts, delegate, party);
            }
        }
    }
}

fn count_ordinary(core: &Core, counts: &mut OrdinaryDelegates, delegate: &tasks::TaskRecord, party: bool) {
    let waiting = match delegate.phase {
        tasks::Phase::Waiting | tasks::Phase::Held { .. } => true,
        tasks::Phase::Active(_) | tasks::Phase::Closing(_) => {
            // Use the same live count as the delegate's chip (a gathering hides application delegates).
            core.tasks.live_delegate_count(delegate) == 0
                && (party || kept(core, delegate, activity(core, delegate).0).is_some())
        }
        tasks::Phase::Ended(_) => return,
    };
    let count = if waiting { &mut counts.waiting } else { &mut counts.running };
    *count = count.saturating_add(1);
    counts.total = counts.total.saturating_add(1);
}

/// Only the subject needs full records; below it only the oldest party entry can become a record.
fn project(core: &Core, limits: &Limits, row: &tasks::TaskRecord, tally: Option<&mut OrdinaryDelegates>) -> Projection {
    if let tasks::Phase::Ended(_) = row.phase {
        return Projection { waits: empty(), on: WaitsOn::Nothing, phases: PhaseCounts::ZERO, due_wait: None };
    }
    let mut tree = Tree { phases: PhaseCounts::ZERO, oldest: None, entries: 0 };
    let entries = own::party_entries(core, limits, row);
    tree.visit(row, &entries);
    let mut own = own::Own::new();
    for entry in &entries {
        own.party(core, limits, row, entry);
    }
    drop(entries);
    tree.below(core, limits, row, tally);

    let due_wait = due_wait(core, row);
    let (working, parked) = activity(core, row);
    own.finish(core, limits, row, working, parked, due_wait);
    let party = match tree.oldest {
        Some((entry, number)) => {
            let (candidate, holder) = if number == row.number {
                (row, own.hears(core, limits, row))
            } else {
                let candidate = core.tasks.task(number).expect("the party wait belongs to a live task");
                (candidate, crate::admission::escalation::wait_holder(core, limits, candidate, None))
            };
            Some(own::party(core, limits, candidate, &entry, holder))
        }
        None => None,
    };
    let own = own.into_records();
    let on = summary(core, limits, row, party.as_ref(), tree.entries, working, &own);
    let first = match party {
        Some(_) => party,
        None if working => None,
        None => match own.first() {
            Some(wait) => Some(wait.clone()),
            None => None,
        },
    };
    let mut nearest = None;
    if let Some(wait) = &first {
        approach(&mut nearest, wait);
    }
    for wait in own.values() {
        approach(&mut nearest, wait);
    }
    let count = u32::try_from(own.len()).expect("bounded waits");
    let mut lines = List::with_capacity(limits.documents.lines);
    for wait in own.into_values().take(skein_lib::usize_of(limits.documents.lines)) {
        lines.push(wait).expect("document wait lines");
    }
    Projection { waits: Waits { first, nearest, own: lines, count }, on, phases: tree.phases, due_wait }
}

fn due_wait(core: &Core, row: &tasks::TaskRecord) -> Option<crate::documents::TaskRunWait> {
    match row.phase {
        tasks::Phase::Active(tasks::Active::Due) => crate::documents::run_wait(core, row),
        tasks::Phase::Active(_)
        | tasks::Phase::Waiting
        | tasks::Phase::Held { .. }
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_) => None,
    }
}

fn activity(core: &Core, row: &tasks::TaskRecord) -> (bool, Option<Wall>) {
    match row.phase {
        tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) => {
            if let Some(value) = core.fleet.observation(Token::new(row.number), Token::new(attempt))
                && value.activity == fleet::Activity::Waiting
            {
                (false, Some(value.since))
            } else {
                (true, None)
            }
        }
        tasks::Phase::Active(tasks::Active::Idle) => {
            let since = match row.news_wait() {
                Some(wait) => wait.since,
                None => row.phase_since,
            };
            (false, Some(since))
        }
        tasks::Phase::Active(tasks::Active::Due | tasks::Active::Preparing | tasks::Active::BackingOff { .. })
        | tasks::Phase::Waiting
        | tasks::Phase::Held { .. }
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_) => (false, None),
    }
}

fn approach(nearest: &mut Option<Nearest>, wait: &Wait) {
    if let Bound::At { at, then } = wait.bound {
        if let Some(previous) = nearest
            && previous.at <= at
        {
            return;
        }
        *nearest = Some(Nearest { at, then, kind: wait.kind });
    }
}

fn summary(
    core: &Core,
    limits: &Limits,
    row: &tasks::TaskRecord,
    party: Option<&Wait>,
    entries: u32,
    working: bool,
    own: &own::Records,
) -> WaitsOn {
    if let Some(wait) = party
        && let WaitObject::Entry { kind, at } = wait.object
    {
        let whom = match at {
            tasks::EscalationHolder::Person(person) => people::Whom::Person(person),
            tasks::EscalationHolder::Role { project, role } => people::Whom::Role { project, role },
            tasks::EscalationHolder::Task(_) => unreachable!("the line's oldest entry is in a party inbox"),
        };
        return WaitsOn::Party { whom, entries, task: wait.task, kind };
    }
    if working {
        return WaitsOn::Nothing;
    }
    match kept(core, row, working) {
        Some(Keep::Question(number)) => return WaitsOn::Question { number },
        Some(Keep::Dependencies) => return dependencies(core, limits, row),
        None => {}
    }
    for wait in own.values() {
        match wait.kind {
            WaitKind::Step | WaitKind::Room | WaitKind::Turn | WaitKind::SignOff => return WaitsOn::Nothing,
            WaitKind::Delegate => return WaitsOn::Delegates,
            WaitKind::News => return WaitsOn::News,
            WaitKind::Party
            | WaitKind::Question
            | WaitKind::Dependency
            | WaitKind::Resource
            | WaitKind::Account
            | WaitKind::Host => {}
        }
    }
    // Closing has no records of its own, but the compatibility view still names live delegates.
    if let tasks::Phase::Closing(_) = row.phase
        && !row.delegates.is_empty()
    {
        return WaitsOn::Delegates;
    }
    WaitsOn::Nothing
}

enum Keep {
    Question(u64),
    Dependencies,
}

// Both the wait summary and the tally read the same keep facts, without building a delegate's records.
fn kept(core: &Core, row: &tasks::TaskRecord, working: bool) -> Option<Keep> {
    if !working && let tasks::Phase::Active(_) = row.phase {
        // Name the lowest question number, not the earliest wall reading.
        let mut first = match row.requester {
            tasks::Party::Task(_) => None,
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => tasks::own_question(row),
        };
        for credit in &row.questions {
            if own::task_question_place(core, row, credit).is_some() {
                first = Some(first.unwrap_or(credit.number).min(credit.number));
            }
        }
        if let Some(number) = first {
            return Some(Keep::Question(number));
        }
        if !row.waiting_on.is_empty() {
            return Some(Keep::Dependencies);
        }
    }
    None
}

fn dependencies(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> WaitsOn {
    let mut order = List::with_capacity(u32::try_from(row.waiting_on.len()).expect("bounded dependencies"));
    for &number in &row.waiting_on {
        // WaitsOn orders by the dependency's creation, not by when it was added here.
        let made = match core.tasks.task(number) {
            Some(row) => row.created_at,
            None => Wall::EPOCH,
        };
        order.push((made, number)).expect("bounded dependency count");
    }
    let count = order.len();
    let mut order = order.into_boxed();
    order.sort_unstable();
    let mut pending = List::with_capacity(limits.documents.lines);
    for (_, number) in order.into_iter().take(skein_lib::usize_of(limits.documents.lines)) {
        pending.push(number).expect("bounded pending dependencies");
    }
    WaitsOn::Dependencies { pending, count }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_procedure_floor_keeps_the_first_accepted_report_time() {
        let (mut core, _) = crate::tests::core();
        let _bootstrap = core.decision_header(false);
        assert_eq!(core.wait_floor(WaitKind::Step), None);
        core.set_wait_floor(WaitKind::Step, Wall::from_nanos(20));
        let Some(crate::Record::Core(crate::CoreRecord::Deployment(header))) = core.decision_header(false) else {
            panic!("first report writes the floor");
        };
        assert_eq!(header.wait_floor(WaitKind::Step), Some(Wall::from_nanos(20)));
        core.set_wait_floor(WaitKind::Step, Wall::from_nanos(30));
        assert_eq!(core.wait_floor(WaitKind::Step), Some(Wall::from_nanos(20)));
        assert!(core.decision_header(false).is_none());
    }
}
