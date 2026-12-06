//! The facts and clocks of a task's own waits (jig/docs/design/domain/engine/waits.md, 3 and 5).

use crate::{
    AtBound, Bound, Core, Limits, Unbounded, Wait, WaitDeferral, WaitKind, WaitObject,
    admission::escalation::wait_holder,
};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_domain_people::{DEPLOYMENT, Entry, EntryKind, Proposer, Role, Whom};
use jig_domain_tasks::{self as tasks, Escalation, EscalationHolder as Holder, Party, Phase, TaskRecord};
use skein_lib::{Duration, List, Wall};

use crate::documents::{TaskRunWait, TaskSourceState, TaskWaitWhy};

pub(super) struct Records {
    // The common single-record case needs no tree or sort key.
    only: Option<Wait>,
    // The last key preserves the inbox order of proposals projected to several roles.
    ordered: BTreeMap<(u8, Wall, u64, usize), Wait>,
}

impl Records {
    const fn new() -> Self {
        Self { only: None, ordered: BTreeMap::new() }
    }

    fn insert(&mut self, wait: Wait) {
        if self.ordered.is_empty() {
            match self.only.take() {
                Some(first) => self.insert_ordered(first),
                None => {
                    self.only = Some(wait);
                    return;
                }
            }
        }
        self.insert_ordered(wait);
    }

    pub(super) fn len(&self) -> usize {
        if self.only.is_some() { 1 } else { self.ordered.len() }
    }

    pub(super) fn first(&self) -> Option<&Wait> {
        match &self.only {
            Some(wait) => Some(wait),
            None => match self.ordered.first_key_value() {
                Some((_, wait)) => Some(wait),
                None => None,
            },
        }
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &Wait> + '_ {
        self.only.iter().chain(self.ordered.values())
    }

    pub(super) fn into_values(self) -> impl Iterator<Item = Wait> {
        self.only.into_iter().chain(self.ordered.into_values())
    }

    pub(super) fn into_boxed(self) -> Box<[Wait]> {
        if let Some(only) = self.only {
            return Box::new([only]);
        }
        let mut waits = List::allocated(u32::try_from(self.ordered.len()).expect("bounded waits"));
        for wait in self.ordered.into_values() {
            waits.push(wait).expect("one slot per wait");
        }
        waits.into_boxed()
    }

    fn address(&mut self, hears: Option<Holder>) {
        if let Some(wait) = &mut self.only {
            wait.hears = hears;
        }
        for wait in self.ordered.values_mut() {
            wait.hears = hears;
        }
    }

    fn insert_ordered(&mut self, wait: Wait) {
        let key = (group(wait.kind), wait.since, object_number(&wait), self.ordered.len());
        assert!(self.ordered.insert(key, wait).is_none(), "distinct wait position");
    }
}

pub(super) struct Own {
    records: Records,
    hears: Hears,
}

// A row with no records never needs its escalation route.
enum Hears {
    Unread,
    Read(Option<Holder>),
}

impl Own {
    pub(super) const fn new() -> Self {
        Self { records: Records::new(), hears: Hears::Unread }
    }

    pub(super) const fn unaddressed() -> Self {
        Self { records: Records::new(), hears: Hears::Read(None) }
    }

    pub(super) fn hears(&mut self, core: &Core, limits: &Limits, row: &TaskRecord) -> Option<Holder> {
        if let Hears::Read(hears) = self.hears {
            return hears;
        }
        let hears = wait_holder(core, limits, row, None);
        self.hears = Hears::Read(hears);
        hears
    }

    pub(super) fn party(&mut self, core: &Core, limits: &Limits, row: &TaskRecord, fact: &Entry) {
        let hears = self.hears(core, limits, row);
        self.records.insert(party(core, limits, row, fact, hears));
    }

    pub(super) fn into_records(self) -> Records {
        self.records
    }

    fn push(&mut self, task: u64, kind: WaitKind, object: WaitObject, since: Wall, bound: Bound) {
        self.records.insert(Wait {
            task,
            kind,
            object,
            since,
            bound: not_before(bound, since),
            hears: None,
            deferral: None,
        });
    }

    pub(super) fn finish(
        &mut self,
        core: &Core,
        limits: &Limits,
        row: &TaskRecord,
        working: bool,
        parked: Option<Wall>,
        due_wait: Option<TaskRunWait>,
    ) {
        match row.phase {
            Phase::Closing(_) | Phase::Ended(_) => return,
            Phase::Active(_) | Phase::Waiting | Phase::Held { .. } => {}
        }
        self.task_entries(core, limits, row);
        self.questions(core, limits, row);
        self.dependencies(core, row);
        if !working {
            self.resource(core, limits, row);
            self.run(core, limits, row, due_wait);
            if let Some(since) = parked {
                if let Some(report) = core.waits.report(row.number) {
                    for wait in report {
                        let since = core.wait_since(wait.kind, wait.since);
                        let deadline = tasks::deadline(row, core.decision.wall());
                        let record = super::reports::reported_wait(row.number, wait, since, limits.waits, deadline);
                        self.records.insert(record);
                    }
                } else if row.delegates.is_empty() {
                    self.news(core, limits, row, since);
                }
            }
            for number in &row.delegates {
                let Some(delegate) = core.tasks.task(*number) else { continue };
                self.push(
                    row.number,
                    WaitKind::Delegate,
                    WaitObject::Task(*number),
                    core.wait_since(WaitKind::Delegate, after_release(row, delegate.created_at)),
                    deadline(core, row),
                );
            }
        }
        if self.records.len() != 0
            && let Some(hears) = self.hears(core, limits, row)
        {
            self.records.address(Some(hears));
        }
    }

    fn task_entries(&mut self, core: &Core, limits: &Limits, row: &TaskRecord) {
        if let Escalation::Waiting { holder: at @ Holder::Task(_), revision, since, .. } = row.escalation {
            let hears = self.hears(core, limits, row);
            self.records.insert(entry(core, limits, row, EntryKind::Escalation { revision }, at, since, hears));
        }
        if let Some(proposal) = &row.proposal
            && let tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Task(task), since, .. } =
                proposal.state
        {
            let kind = EntryKind::Proposal { proposer: Proposer::Task(row.number), number: proposal.number };
            let hears = self.hears(core, limits, row);
            self.records.insert(entry(core, limits, row, kind, Holder::Task(task), since, hears));
        }
    }

    fn questions(&mut self, core: &Core, limits: &Limits, row: &TaskRecord) {
        for credit in &row.questions {
            if let Some(wait) = task_question(core, limits, row, credit) {
                self.records.insert(wait);
            }
        }
    }

    fn dependencies(&mut self, core: &Core, row: &TaskRecord) {
        if let Phase::Waiting | Phase::Active(_) | Phase::Held { was: tasks::Was::Active(_), .. } = row.phase {
            for number in &row.waiting_on {
                let mut since = row.created_at;
                for added in &row.added {
                    if added.task == *number {
                        since = added.at;
                        break;
                    }
                }
                let since = core.wait_since(WaitKind::Dependency, after_release(row, since));
                self.push(row.number, WaitKind::Dependency, WaitObject::Task(*number), since, deadline(core, row));
            }
        }
    }

    fn resource(&mut self, core: &Core, limits: &Limits, row: &TaskRecord) {
        if let Some(joined) = row.hold_wait_since
            && let Some((name, holder)) = core.tasks.resource_wait(row)
        {
            let since = core.wait_since(WaitKind::Resource, row.hold_bound_since.unwrap_or(joined));
            self.push(
                row.number,
                WaitKind::Resource,
                WaitObject::Resource { name, holder },
                since,
                clock(since, limits.tasks.hold_wait, None, AtBound::Hold),
            );
        }
    }

    fn run(&mut self, core: &Core, limits: &Limits, row: &TaskRecord, due_wait: Option<TaskRunWait>) {
        let wait = if let Phase::Active(tasks::Active::BackingOff { until }) = row.phase {
            // Backoff has a reset but need not have a source to name.
            TaskRunWait::Account {
                account: row.kept_account(),
                source: None,
                why: TaskWaitWhy::Source(TaskSourceState::Later { until: Some(until) }),
            }
        } else if let Some(wait) = due_wait {
            wait
        } else {
            return;
        };
        let (kind, figure, reset) = run_clock(limits.waits, wait);
        let since = core.wait_since(kind, row.phase_since);
        let from = since.max(reset.unwrap_or(since));
        self.push(
            row.number,
            kind,
            WaitObject::Run(wait),
            since,
            clock(from, figure, tasks::deadline(row, core.decision.wall()), AtBound::Hold),
        );
    }

    fn news(&mut self, core: &Core, limits: &Limits, row: &TaskRecord, since: Wall) {
        let since = core.wait_since(WaitKind::News, since);
        let mut subscriptions = List::with_capacity(4);
        let mut timer = None;
        for subscription in &row.subscriptions {
            if subscriptions.room() > 0 {
                subscriptions.push(subscription.number).expect("four subscription numbers");
            }
            match subscription.kind {
                tasks::SubscriptionKind::Timer { at, .. } => {
                    timer = Some(timer.unwrap_or(at).min(at));
                }
                tasks::SubscriptionKind::Task { .. } | tasks::SubscriptionKind::Topic { .. } => {}
            }
        }
        let bound = news_bound(row, since, limits.waits.news, core.decision.wall());
        self.push(row.number, WaitKind::News, WaitObject::News { subscriptions, timer }, since, bound);
    }
}

pub(super) fn news_bound(row: &TaskRecord, since: Wall, figure: Duration, wall: Wall) -> Bound {
    let deadline = tasks::deadline(row, wall);
    if deadline.is_none() && (row.flags.conversation || row.flags.ended_by == tasks::EndedBy::Standing) {
        Bound::None(Unbounded::Standing)
    } else {
        clock(since, figure, deadline, AtBound::Hold)
    }
}

// Release starts a new task wait. The original additions and delegate
// creations are still the facts for waits that haven't been released.
fn after_release(row: &TaskRecord, since: Wall) -> Wall {
    if (row.due_reason == tasks::Why::Released || row.due_reason == tasks::Why::Measured)
        && let Phase::Waiting | Phase::Active(tasks::Active::Idle) = row.phase
    {
        since.max(row.phase_since)
    } else {
        since
    }
}

pub(super) fn run_clock(figures: crate::Figures, wait: TaskRunWait) -> (WaitKind, Duration, Option<Wall>) {
    match wait {
        TaskRunWait::Worker { until, .. } => (WaitKind::Host, figures.host, Some(until)),
        TaskRunWait::Host
        | TaskRunWait::Refused(_)
        | TaskRunWait::Account { why: TaskWaitWhy::Host | TaskWaitWhy::Untooled { .. }, .. } => {
            (WaitKind::Host, figures.host, None)
        }
        TaskRunWait::Account {
            why: TaskWaitWhy::Source(TaskSourceState::Later { until } | TaskSourceState::Limited { until }),
            ..
        } => (WaitKind::Account, figures.account, until),
        TaskRunWait::Account { .. } | TaskRunWait::Credential => (WaitKind::Account, figures.account, None),
    }
}

fn group(kind: WaitKind) -> u8 {
    match kind {
        WaitKind::Party => 0,
        WaitKind::Question => 1,
        WaitKind::Dependency => 2,
        WaitKind::Resource => 3,
        WaitKind::Account | WaitKind::Host => 4,
        WaitKind::Step | WaitKind::Room | WaitKind::Turn | WaitKind::SignOff => 5,
        WaitKind::Delegate => 6,
        WaitKind::News => 7,
    }
}

fn object_number(wait: &Wait) -> u64 {
    match wait.object {
        WaitObject::Entry { kind, .. } => match kind {
            EntryKind::Words { message }
            | EntryKind::Question { message }
            | EntryKind::Reply { message }
            | EntryKind::ChatReply { message } => message,
            EntryKind::Proposal { number, .. } => number,
            EntryKind::Escalation { revision } => revision,
            EntryKind::PersonTask => wait.task,
        },
        WaitObject::Question { number, .. } | WaitObject::Task(number) => number,
        WaitObject::Resource { .. } | WaitObject::Run(_) | WaitObject::News { .. } => 0,
        WaitObject::Procedure { ref things, .. } => match things.get(0) {
            Some(thing) => thing.number,
            None => 0,
        },
    }
}

/// The owner can move a policy proposal that has no deciding role in the
/// task's inbox projection (jig/docs/design/domain/engine/waits.md, 3).
pub(super) fn policy_entry(row: &TaskRecord, inbox: &[Entry]) -> Option<Entry> {
    if let Phase::Closing(_) | Phase::Ended(_) = row.phase {
        return None;
    }
    let proposal = row.proposal.as_ref()?;
    let tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Policy { project, kind }, since, .. } =
        proposal.state
    else {
        return None;
    };
    for entry in inbox {
        if let EntryKind::Proposal { .. } = entry.kind {
            return None;
        }
    }
    let project = if kind == tasks::ProposalKind::Settings { DEPLOYMENT } else { project };
    Some(Entry {
        task: row.number,
        project: row.project,
        whom: Whom::Role { project, role: Role::Owner.number() },
        kind: EntryKind::Proposal { proposer: Proposer::Task(row.number), number: proposal.number },
        at: since,
    })
}

/// The holder's received questions, as the askers' own waits (jig/docs/design/domain/engine/waits.md, 4).
pub(crate) fn received(core: &Core, limits: &Limits, holder: u64) -> (List<Wait>, u32) {
    let mut records = Records::new();
    for question in &core.tasks.held_questions(holder) {
        let row = core.tasks.task(question.asker).expect("held question retains its asker");
        if !crate::inbox::questions_live(&row.phase) {
            continue;
        }
        for credit in &row.questions {
            if credit.number == question.number {
                if let Some(wait) = task_question(core, limits, row, credit) {
                    records.insert(wait);
                }
                break;
            }
        }
    }
    let count = u32::try_from(records.len()).expect("bounded received questions");
    let mut lines = List::with_capacity(limits.documents.lines);
    for mut wait in records.into_values().take(skein_lib::usize_of(limits.documents.lines)) {
        let row = core.tasks.task(wait.task).expect("wait retains its asker");
        wait.hears = wait_holder(core, limits, row, None);
        lines.push(wait).expect("document received lines");
    }
    (lines, count)
}

/// The same clock used by the asker's wait records and alarms.
pub(super) fn task_question(
    core: &Core,
    limits: &Limits,
    row: &TaskRecord,
    credit: &tasks::QuestionCredit,
) -> Option<Wait> {
    let (answerer, at) = task_question_place(core, row, credit)?;
    let holder = Holder::Task(answerer);
    let since = core.wait_since(WaitKind::Question, at);
    let (link, from) = question_timing(core, row.number, credit.number, since);
    let deadline = tasks::deadline(row, core.decision.wall());
    let then = question_bound(core, limits, row, holder);
    let bound = match link {
        None => clock(from, limits.waits.question, deadline, then),
        Some(above) => match deadline {
            Some(at) => Bound::At { at, then },
            None => Bound::None(Unbounded::Behind(match above {
                tasks::AskedAbove::Question(_) => answerer,
                tasks::AskedAbove::Task(task) => task,
            })),
        },
    };
    Some(Wait {
        task: row.number,
        kind: WaitKind::Question,
        object: WaitObject::Question { number: credit.number, answerer },
        since,
        bound: not_before(bound, since),
        hears: None,
        deferral: question_deferral(core, row.number, credit.number),
    })
}

pub(super) fn question_timing(
    core: &Core,
    asker: u64,
    question: u64,
    since: Wall,
) -> (Option<tasks::AskedAbove>, Wall) {
    match core.tasks.question_holding(asker, question) {
        Some(holding) => (holding.escalated, since.max(holding.recount.unwrap_or(since))),
        None => (None, since),
    }
}

pub(super) fn task_question_place(
    core: &Core,
    row: &TaskRecord,
    credit: &tasks::QuestionCredit,
) -> Option<(u64, Wall)> {
    if credit.offer.is_none() && credit.addressed() != row.requester {
        return None;
    }
    let (holder, at) = question_place(core, row, credit)?;
    let Holder::Task(answerer) = holder else { return None };
    Some((answerer, at))
}

fn question_deferral(core: &Core, asker: u64, question: u64) -> Option<WaitDeferral> {
    let deferral = core.tasks.question_deferral(asker, question)?;
    Some(WaitDeferral { until: deferral.until, words: deferral.words.clone(), since: deferral.since })
}

pub(super) fn deferral_bound(core: &Core, limits: &Limits, asker: u64, question: u64) -> Option<Wall> {
    let row = core.tasks.task(asker)?;
    if !crate::inbox::questions_live(&row.phase) {
        return None;
    }
    for credit in &row.questions {
        if credit.number != question {
            continue;
        }
        let wait = if let Some(wait) = task_question(core, limits, row, credit) {
            wait
        } else {
            let entry = party_question(core, row, credit)?;
            party(core, limits, row, &entry, None)
        };
        return match wait.bound {
            Bound::At { at, .. } => Some(at),
            Bound::None(Unbounded::Behind(_)) => {
                // The link suspends offers, not admission to a previously bounded holding.
                let (_, from) = question_timing(core, asker, question, wait.since);
                Some(figure_at(from, limits.waits.question))
            }
            Bound::None(Unbounded::NoDeadline | Unbounded::Standing | Unbounded::OperatorHold | Unbounded::Outage) => {
                None
            }
        };
    }
    None
}

fn question_place(core: &Core, row: &TaskRecord, credit: &tasks::QuestionCredit) -> Option<(Holder, Wall)> {
    if let Some(offer) = &credit.offer {
        return Some((offer.holder, offer.since));
    }
    let holder = match credit.answerer {
        Party::Task(task) => Holder::Task(task),
        Party::Person(person) => Holder::Person(person),
        Party::Deployment { .. } => unreachable!("questions wait at a task or person"),
    };
    let question = tasks::OpenQuestion { asker: row.number, number: credit.number, line: credit.line };
    let since = match core.open_question_fact(question) {
        Some((at, _)) => at,
        None => match holder {
            Holder::Task(_) => row.phase_since,
            Holder::Person(_) | Holder::Role { .. } => return None,
        },
    };
    Some((holder, since))
}

fn question_bound(core: &Core, limits: &Limits, row: &TaskRecord, holder: Holder) -> AtBound {
    if crate::admission::escalation::next_question_holder(core, limits, row, holder).is_some() {
        AtBound::PassUp
    } else {
        AtBound::Overdue
    }
}

/// The first and offered links can both answer, but a reader who has both
/// sees only the first. The wait belongs to the asker's credit, even when the
/// inbox shows the asked task's link.
pub(super) fn party_entries(core: &Core, limits: &Limits, row: &TaskRecord) -> List<Entry> {
    let inbox = core.waiting_entries(limits, row);
    let mut entries = List::uncapped();
    for fact in inbox.iter().chain(policy_entry(row, &inbox).iter()) {
        if let EntryKind::Question { message } = fact.kind
            && core.tasks.question_ticket(row.number, message).is_some()
        {
            continue;
        }
        if let Some(fact) = party_fact(row, *fact) {
            entries.push(fact).expect("bounded party facts");
        }
    }
    if crate::inbox::questions_live(&row.phase) {
        for credit in &row.questions {
            if let Some(entry) = party_question(core, row, credit) {
                entries.push(entry).expect("one fact per open credit");
            }
        }
    }
    entries
}

fn party_question(core: &Core, row: &TaskRecord, credit: &tasks::QuestionCredit) -> Option<Entry> {
    let (holder, at) = question_place(core, row, credit)?;
    crate::inbox::question_entry(row, credit.number, holder, at)
}

/// The second inbox entry is another way to answer, not another wait.
fn party_fact(row: &TaskRecord, fact: Entry) -> Option<Entry> {
    match fact.kind {
        EntryKind::PersonTask => {
            let current = person_place(row, fact)?;
            if row.taken_by().is_none() && fact.whom != current.whom { None } else { Some(current) }
        }
        EntryKind::Question { .. } | EntryKind::Escalation { .. } | EntryKind::Proposal { .. } => Some(fact),
        EntryKind::Words { .. } | EntryKind::Reply { .. } | EntryKind::ChatReply { .. } => None,
    }
}

fn person_place(row: &TaskRecord, mut fact: Entry) -> Option<Entry> {
    if let Some(offer) = row.person_wait()?.offer {
        fact.whom = crate::inbox::person_whom(row.project, offer.holder);
        fact.at = offer.since;
    }
    Some(fact)
}

pub(super) fn inbox_wait(core: &Core, limits: &Limits, row: &TaskRecord, fact: Entry) -> Option<Wait> {
    match fact.kind {
        EntryKind::Question { message } => {
            let asker = match question_asker(core, row, message) {
                Some(asker) => core.tasks.task(asker).unwrap_or(row),
                None => row,
            };
            for credit in &asker.questions {
                if credit.number == message {
                    let current = party_question(core, asker, credit)?;
                    return Some(party(core, limits, asker, &current, None));
                }
            }
            Some(party(core, limits, row, &fact, None))
        }
        EntryKind::PersonTask => Some(party(core, limits, row, &person_place(row, fact)?, None)),
        EntryKind::Escalation { .. } | EntryKind::Proposal { .. } => Some(party(core, limits, row, &fact, None)),
        EntryKind::Words { .. } | EntryKind::Reply { .. } | EntryKind::ChatReply { .. } => None,
    }
}

// The first inbox entry links to the asked task. Its question line names the
// credit owner; the offered entry links straight to the credit owner instead.
fn question_asker(core: &Core, row: &TaskRecord, message: u64) -> Option<u64> {
    for position in &row.question_lines {
        if position.message == message {
            let line = core.inbox.question(row.number, position.line)?;
            if let tasks::Line::Words { by: Party::Task(asker), .. } = line.line {
                return Some(asker);
            }
        }
    }
    None
}

pub(super) fn party(core: &Core, limits: &Limits, row: &TaskRecord, fact: &Entry, hears: Option<Holder>) -> Wait {
    let at = match fact.whom {
        Whom::Person(person) => Holder::Person(person),
        Whom::Role { project, role } => Holder::Role { project, role },
    };
    entry(core, limits, row, fact.kind, at, fact.at, hears)
}

fn entry(
    core: &Core,
    limits: &Limits,
    row: &TaskRecord,
    kind: EntryKind,
    at: Holder,
    since: Wall,
    hears: Option<Holder>,
) -> Wait {
    let passes = match kind {
        EntryKind::Proposal { .. } => match at {
            Holder::Role { .. } => false,
            Holder::Task(task) => proposal_passes(core, limits, row, tasks::ProposalHolder::Task(task)),
            Holder::Person(person) => proposal_passes(core, limits, row, tasks::ProposalHolder::Person(person)),
        },
        EntryKind::PersonTask => crate::admission::escalation::next_person_holder(core, limits, row).is_some(),
        EntryKind::Question { .. } => question_bound(core, limits, row, at) == AtBound::PassUp,
        EntryKind::Escalation { .. } => match wait_holder(core, limits, row, Some(at)) {
            Some(next) => next != at,
            None => false,
        },
        EntryKind::Words { .. } | EntryKind::Reply { .. } | EntryKind::ChatReply { .. } => {
            unreachable!("a reply is not a wait")
        }
    };
    let then = if passes { AtBound::PassUp } else { AtBound::Overdue };
    let (since, bound) = match kind {
        EntryKind::Question { .. } => {
            party_clock(core, since, limits.waits.party, tasks::deadline(row, core.decision.wall()), then)
        }
        EntryKind::Escalation { .. } => party_clock(core, since, limits.tasks.escalation_stall, None, then),
        EntryKind::Proposal { .. } => proposal_clock(core, limits, since, then),
        EntryKind::PersonTask => {
            party_clock(core, since, row.person_wait().expect("answerable person interval").stall, None, then)
        }
        EntryKind::Words { .. } | EntryKind::Reply { .. } | EntryKind::ChatReply { .. } => {
            unreachable!("a reply is not a wait")
        }
    };
    // A question waits here only at a person or role, neither of which defers.
    Wait {
        task: row.number,
        kind: WaitKind::Party,
        object: WaitObject::Entry { kind, at },
        since,
        bound,
        hears,
        deferral: None,
    }
}

pub(super) fn proposal_clock(core: &Core, limits: &Limits, since: Wall, then: AtBound) -> (Wall, Bound) {
    party_clock(core, since, limits.tasks.proposal_stall, None, then)
}

fn party_clock(core: &Core, since: Wall, figure: Duration, deadline: Option<Wall>, then: AtBound) -> (Wall, Bound) {
    let since = core.wait_since(WaitKind::Party, since);
    (since, not_before(clock(since, figure, deadline, then), since))
}

fn proposal_passes(core: &Core, limits: &Limits, row: &TaskRecord, holder: tasks::ProposalHolder) -> bool {
    let Some(proposal) = &row.proposal else { return false };
    core.proposal_holder(limits, row.number, &proposal.action, proposal.as_holder, Some(holder), core.decision.wall())
        .is_some()
}

// A deadline already passed when the wait begins is due immediately. Keep the
// episode's since intact, including any upgrade floor.
pub(super) fn not_before(bound: Bound, since: Wall) -> Bound {
    match bound {
        Bound::At { at, then } => Bound::At { at: at.max(since), then },
        Bound::None(why) => Bound::None(why),
    }
}

pub(super) fn clock(since: Wall, figure: Duration, deadline: Option<Wall>, then: AtBound) -> Bound {
    let due = figure_at(since, figure);
    Bound::At { at: due.min(deadline.unwrap_or(due)), then }
}

fn deadline(core: &Core, row: &TaskRecord) -> Bound {
    match tasks::deadline(row, core.decision.wall()) {
        Some(at) => Bound::At { at, then: AtBound::Hold },
        None => Bound::None(Unbounded::NoDeadline),
    }
}

pub(super) fn figure_at(since: Wall, figure: Duration) -> Wall {
    Wall::from_nanos(since.as_nanos().saturating_add(figure.as_nanos()))
}
