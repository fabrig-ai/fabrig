//! In-flight write lanes and uncertain-effect recovery (forge/client-effects.md, section 1, and forge/client.md, section 8
//! ).
//!
//! The client holds execution copies, not the top's durable outbox entries.
//! It never chooses effects or sends their news. `make` accepts a committed
//! entry; each lane moves Due → Busy → Due, Waiting, or settled. Recovery
//! searches by key or resulting state before retrying after the saved
//! lifetime. `Progress` gives the top a new durable position, and `Outcome`
//! reports settlement; the parent commits them before releasing calls.
pub(crate) mod answer;
pub(crate) mod find;
pub(crate) mod queue;
pub(crate) mod retry;
pub(crate) mod stop;
mod update;
use crate::calls::{self, Owner};
use crate::domain::{Alarm, Domain};
use crate::{
    Attempt, Condition, Entry, Fact, Limits, Made, Outcome, Position, Priority, Recovery, RecoveryClock, Request,
    bounds, recovery,
};
use alloc::boxed::Box;
use skein_forge::api::{self, Answer, Commit, Error, Op, Read, Repository, Write};
use skein_lib::{Duration, Env, Map, Queue, Time, Wall};

#[derive(Hash, Debug)]
pub(crate) struct Outbox {
    entries: Map<u64, Writing>,
    ready: bool,
    settling: bool,
    clock: RecoveryClock,
    stop: stop::State,
}
#[derive(Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent recovery facts of one outbox write")]
struct Writing {
    entry: Entry,
    lane: Lane,
    clock: Time,
    state: State,
    look: queue::Look,
    update: Option<update::Look>,
    items: Option<crate::paging::Items>,
    uncertain: bool,
    restart_checked: bool,
    withdrawn: bool,
    /// A person asked for it again: not found after its lifetime, it is made anew.
    again: bool,
    awaiting_outcome: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Lane {
    repository: Repository,
    number: Option<u64>,
}
#[derive(Hash, Debug)]
enum State {
    Due(Phase),
    Busy(Phase),
    Waiting(Phase),
}
#[derive(PartialEq, Eq, Hash, Debug)]
enum Phase {
    Clock,
    Check,
    CheckBase { branch: Box<[u8]> },
    Make,
    Queued,
    Find { page: u32, after: u64, skip: u32 },
    DispatchRuns { head: Commit, page: u32 },
    Ancestry { head: Commit, base: Commit },
    AfterUpdate,
    AfterMerge { merged: Commit },
}
impl Domain {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_entry(&self, number: u64) -> Option<&Entry> {
        Some(&self.outbox.entries.get(&number)?.entry)
    }
}

impl Outbox {
    pub(crate) fn new(l: &Limits) -> Outbox {
        Outbox {
            entries: Map::with_capacity(l.entries),
            ready: false,
            settling: false,
            clock: RecoveryClock::Monotonic,
            stop: stop::State::Running,
        }
    }
    pub(crate) fn finds_owed(&self, forge: u16) -> u32 {
        let mut owed = 0_u32;
        for (_, writing) in &self.entries {
            if writing.entry.repository.forge == forge && !writing.restart_checked {
                owed = owed.checked_add(1).expect("entries fit their limit");
            }
        }
        owed
    }
    pub(crate) fn raise(&mut self, entries: u32) {
        self.entries.raise(entries);
    }
    pub(crate) fn is_ready(&self, keep: &crate::keep::Keep) -> bool {
        if !self.ready {
            return false;
        }
        for (&number, writing) in &self.entries {
            match writing.state {
                State::Due(_) => {
                    if eligible(self, keep, number, writing) && stop::entry(self, number) {
                        return true;
                    }
                }
                State::Busy(_) | State::Waiting(_) => {}
            }
        }
        false
    }
}
/// Whether an entry can be admitted by the client, independent of available room.
#[must_use]
pub fn valid_entry(entry: &Entry, l: &Limits) -> bool {
    if entry.queued && (entry.attempt.is_none() || !is_merge(&entry.effect.write)) {
        return false;
    }
    if entry.attempt.is_some() && entry.start.is_none() {
        return false;
    }
    let Some(held) = bounds::write(&entry.effect.write, l) else {
        return false;
    };
    let condition = match &entry.effect.condition {
        Condition::None | Condition::Update { .. } | Condition::Review { .. } => 0,
        Condition::Merge { base } => base.len(),
    };
    let Some(held) = held.checked_add(u64::try_from(condition).expect("usize fits u64")) else {
        return false;
    };
    if held > u64::from(l.op_bytes) {
        return false;
    }
    match &entry.effect.write {
        Write::Merge { .. } => match entry.effect.condition {
            Condition::Merge { .. } => true,
            Condition::None | Condition::Update { .. } | Condition::Review { .. } => false,
        },
        Write::Update { .. } => match entry.effect.condition {
            Condition::Update { .. } => true,
            Condition::None | Condition::Merge { .. } | Condition::Review { .. } => false,
        },
        Write::Review { key, .. } => match entry.effect.condition {
            Condition::Review { .. } => !key.is_empty(),
            Condition::None | Condition::Merge { .. } | Condition::Update { .. } => false,
        },
        Write::CreateIssue { key, .. } | Write::Post { key, .. } => {
            entry.effect.condition == Condition::None && !key.is_empty()
        }
        Write::OpenPull { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Status { .. }
        | Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => entry.effect.condition == Condition::None,
    }
}
fn lane(entry: &Entry) -> Lane {
    let number = match entry.effect.write {
        Write::Post { number, .. }
        | Write::Review { number, .. }
        | Write::Edit { number, .. }
        | Write::SetReviewers { number, .. }
        | Write::Close { number }
        | Write::Reopen { number }
        | Write::Merge { number, .. }
        | Write::Update { number, .. } => Some(number),
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Status { .. }
        | Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => None,
    };
    Lane { repository: entry.repository, number }
}
fn find(entry: &Entry) -> Phase {
    let position = entry.start.expect("an attempted write has a saved start");
    Phase::Find { page: position.review_page.max(1), after: position.comment, skip: 0 }
}
pub(crate) fn make(d: &mut Domain, env: &Env<Limits>, entry: Entry, again: bool, out: &mut Queue<Request>) {
    let error = if !d.outbox.ready {
        Some(Error::Busy)
    } else if !crate::identity::connected(d, entry.repository) {
        Some(Error::Forbidden)
    } else if !valid_entry(&entry, &env.limits) {
        Some(Error::TooLarge(match crate::measure::effect(&entry.effect) {
            Some(size) if size > u64::from(env.limits.op_bytes) => {
                api::Excess::exact(api::Bound::OpBytes, u64::from(env.limits.op_bytes), size)
            }
            Some(_) | None => api::Excess::unnamed(),
        }))
    } else if d.outbox.entries.len() >= env.limits.entries {
        Some(Error::Busy)
    } else {
        None
    };
    if let Some(error) = error {
        d.fact(Fact::Refused);
        out.push(Request::Outcome { entry: entry.number, task: entry.task, outcome: Outcome::Failed(error) });
        return;
    }
    assert!(!d.outbox.entries.contains_key(&entry.number), "an outbox entry is handed off once");
    if !again && let Some((number, _)) = d.outbox.entries.last() {
        assert!(*number < entry.number, "new entries arrive in commit order");
    }
    let number = entry.number;
    let lane = lane(&entry);
    let uncertain = entry.attempt.is_some();
    let phase = if entry.queued {
        Phase::Queued
    } else if uncertain {
        find(&entry)
    } else {
        Phase::Clock
    };
    let again = again && !entry.queued;
    let update =
        if let Write::Update { .. } = entry.effect.write { Some(update::Look::new(&env.limits)) } else { None };
    d.outbox
        .entries
        .insert(
            number,
            Writing {
                entry,
                lane,
                clock: Time::ZERO,
                state: State::Due(phase),
                look: queue::Look::new(env.now),
                update,
                items: None,
                uncertain,
                restart_checked: !uncertain,
                withdrawn: false,
                again,
                awaiting_outcome: false,
            },
        )
        .expect("outbox admission checked");
}
pub(crate) fn restored(d: &mut Domain, clock: RecoveryClock) {
    assert!(!d.outbox.ready, "restored once");
    d.outbox.ready = true;
    d.outbox.clock = clock;
}
pub(crate) fn start_settle(d: &mut Domain) {
    assert!(d.outbox.ready, "settle follows restore");
    d.outbox.settling = true;
}
/// Entry number and task for each restored write not yet looked for (forge/client.md, 8).
pub(crate) fn unsettled(d: &Domain) -> Box<[(u64, u64)]> {
    let mut owed = skein_lib::List::with_capacity(d.outbox.entries.len());
    if d.outbox.settling && !stop::active(&d.outbox) {
        for (number, row) in &d.outbox.entries {
            if !row.restart_checked {
                owed.push((*number, row.entry.task)).expect("bounded by outbox table");
            }
        }
    }
    owed.into_boxed()
}

pub(crate) fn settle_done(d: &mut Domain) -> bool {
    if !d.outbox.settling {
        return false;
    }
    for (_, entry) in &d.outbox.entries {
        if !entry.restart_checked {
            return false;
        }
    }
    d.outbox.settling = false;
    true
}
pub(crate) fn withdraw(d: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let Some(writing) = d.outbox.entries.get_mut(&number) else {
        return;
    };
    if writing.entry.queued {
        return;
    }
    if writing.entry.attempt.is_some() {
        writing.withdrawn = true;
        match writing.state {
            State::Due(Phase::Make) | State::Waiting(Phase::Make) => {
                finish(d, env, number, Outcome::Withdrawn, out);
            }
            State::Busy(Phase::Make) => {
                if calls::cancel_entry(&mut d.calls, number) {
                    finish(d, env, number, Outcome::Withdrawn, out);
                }
            }
            State::Due(_) | State::Waiting(_) | State::Busy(_) => {}
        }
        return;
    }
    match writing.state {
        State::Due(_) | State::Waiting(_) => {}
        State::Busy(_) => {
            if !calls::cancel_entry(&mut d.calls, number) {
                writing.withdrawn = true;
                return;
            }
        }
    }
    finish(d, env, number, Outcome::Withdrawn, out);
}
pub(crate) fn withdrawn(d: &Domain, number: u64) -> bool {
    match d.outbox.entries.get(&number) {
        Some(w) => w.withdrawn && !w.entry.queued,
        None => false,
    }
}
pub(crate) fn pump(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) -> bool {
    if !d.outbox.ready || d.calls.is_full() {
        return false;
    }
    let mut selected = None;
    for (&number, writing) in &d.outbox.entries {
        match writing.state {
            State::Due(_) => {}
            State::Busy(_) | State::Waiting(_) => continue,
        }
        if eligible(&d.outbox, &d.keep, number, writing) && stop::entry(&d.outbox, number) {
            selected = Some(number);
            break;
        }
    }
    let Some(number) = selected else {
        return false;
    };
    let writing = d.outbox.entries.get_mut(&number).expect("selected entry remains");
    let phase = match core::mem::replace(&mut writing.state, State::Busy(Phase::Clock)) {
        State::Due(phase) => phase,
        State::Busy(_) | State::Waiting(_) => unreachable!("eligible entry is due"),
    };
    if phase == Phase::Make && writing.withdrawn && !writing.entry.queued {
        finish(d, env, number, Outcome::Withdrawn, out);
        return true;
    }
    match phase {
        Phase::Find { .. } => {
            if is_set(&writing.entry.effect.write) {
                retry::not_found(d, env, number, out);
                return true;
            }
        }
        Phase::Clock
        | Phase::Check
        | Phase::CheckBase { .. }
        | Phase::Queued
        | Phase::Make
        | Phase::DispatchRuns { .. }
        | Phase::Ancestry { .. }
        | Phase::AfterUpdate
        | Phase::AfterMerge { .. } => {}
    }
    let op = operation(writing, &phase);
    let repository = writing.entry.repository;
    let priority = match phase {
        Phase::Make => Priority::Write,
        Phase::Clock
        | Phase::Check
        | Phase::CheckBase { .. }
        | Phase::Queued
        | Phase::Find { .. }
        | Phase::DispatchRuns { .. }
        | Phase::Ancestry { .. }
        | Phase::AfterUpdate
        | Phase::AfterMerge { .. } => Priority::Fresh,
    };
    writing.state = State::Busy(phase);
    calls::queue(&mut d.calls, Owner::Entry(number), repository, op, priority);
    false
}
fn operation(w: &mut Writing, phase: &Phase) -> Op {
    let read = match phase {
        // An empty inclusive listing supplies Date without scanning history.
        Phase::Clock => Read::Items { single: false, since: Time::from_nanos(u64::MAX), page: 1, kind: None },
        Phase::CheckBase { branch } => Read::Branch { branch: branch.clone() },
        Phase::Make => return Op::Write(w.entry.effect.write.clone()),
        Phase::DispatchRuns { head, page } => {
            let Write::Dispatch { workflow, .. } = &w.entry.effect.write else {
                unreachable!("dispatch run lookup");
            };
            Read::Runs { workflow: workflow.clone(), commit: *head, page: *page }
        }
        Phase::Ancestry { head, base } => Read::Commits { before: *head, after: *base, page: 1 },
        Phase::Check | Phase::Queued | Phase::AfterUpdate | Phase::AfterMerge { .. } => {
            Read::Pull { number: w.lane.number.expect("conditional effect names an item"), ci: false }
        }
        Phase::Find { page, after, skip } => match &w.entry.effect.write {
            Write::Dispatch { branch, .. } => Read::Branch { branch: branch.clone() },
            Write::Rerun { attempt: job } => Read::Run { run: job.run },
            Write::CreateIssue { .. } => {
                if w.items.is_none() {
                    w.items = Some(crate::paging::Items::first(w.entry.start.expect("find has saved start").at));
                }
                w.items.expect("issue search has a position").read(Some(api::Kind::Issue))
            }
            Write::OpenPull { head, base, .. } => Read::PullFor { head: head.clone(), base: base.clone() },
            Write::Post { number, .. } => Read::Item { number: *number, after: *after, since: Time::ZERO },
            Write::Review { number, .. } => Read::Reviews { number: *number, page: *page, skip: *skip },
            Write::Merge { number, .. } | Write::Update { number, .. } => Read::Pull { number: *number, ci: false },
            Write::CreateBranch { branch, .. } | Write::DeleteBranch { branch } => {
                Read::Branch { branch: branch.clone() }
            }
            Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Status { .. } => unreachable!("set recovery waits before entering make"),
        },
    };
    Op::Read(read)
}
/// Called at submission, before `Request::Call` is emitted. Progress joins
/// the decision, so the parent's commit gate makes both start fields
/// durable before the write can reach the forge.
pub(crate) fn sent(d: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let entry = &d.outbox.entries.get(&number).expect("call belongs to a live entry").entry;
    let position = crate::keep::echo::position(&d.keep, entry);
    let w = d.outbox.entries.get_mut(&number).expect("call belongs to a live entry");
    let phase = match &w.state {
        State::Busy(phase) => phase,
        State::Due(_) | State::Waiting(_) => unreachable!("queued entry is busy"),
    };
    match phase {
        Phase::Make => {
            w.awaiting_outcome = true;
            if w.entry.start.is_none() {
                w.entry.start = Some(Position { at: w.clock, ..position });
            }
            let span = env.limits.lifetime.saturating_add(env.limits.clock_margin);
            let expires = Wall::from_nanos(env.wall.as_nanos().saturating_add(span.as_nanos()));
            w.entry.attempt =
                Some(Attempt { sent: env.now, deadline: env.now.saturating_add(span), wall: env.wall, expires });
            if let Some(look) = &mut w.update {
                look.reset(&env.limits);
            }
            out.push(Request::Progress { entry: w.entry.clone() });
        }
        Phase::Find { .. } | Phase::AfterUpdate => {
            if let Some(look) = &mut w.update {
                look.before_deadline = retry::remaining(&w.entry, d.outbox.clock, env) != Duration::ZERO;
            }
        }
        Phase::Clock
        | Phase::Check
        | Phase::CheckBase { .. }
        | Phase::Queued
        | Phase::DispatchRuns { .. }
        | Phase::Ancestry { .. }
        | Phase::AfterMerge { .. } => {}
    }
}
pub(crate) fn due(d: &mut Domain, number: u64) {
    let w = d.outbox.entries.get_mut(&number).expect("entry alarm belongs to retained entry");
    if let Some(look) = &mut w.update {
        look.waiting = None;
    }
    w.state = match core::mem::replace(&mut w.state, State::Due(Phase::Clock)) {
        State::Waiting(phase) => State::Due(phase),
        State::Due(_) | State::Busy(_) => unreachable!("entry alarm fires while waiting"),
    };
}
pub(crate) fn hinted(d: &mut Domain, env: &Env<Limits>, hint: &api::Hint) {
    let at = env.now.saturating_add(env.limits.hinted);
    let mut after = core::ops::Bound::Unbounded;
    for _ in 0..d.outbox.entries.len() {
        let Some((&number, _)) = d.outbox.entries.range((after, core::ops::Bound::Unbounded)).next() else {
            break;
        };
        after = core::ops::Bound::Excluded(number);
        let w = d.outbox.entries.get_mut(&number).expect("bounded entry remains");
        if w.entry.repository != hint.repository {
            continue;
        }
        let phase = if w.entry.queued { queue::hint(w, &hint.change, at) } else { update::hint(w, &hint.change, at) };
        if let Some(phase) = phase {
            wait(d, number, phase, at);
        }
    }
}
fn check_phase(entry: &Entry) -> Phase {
    match entry.effect.condition {
        Condition::None => Phase::Make,
        Condition::Merge { .. } | Condition::Update { .. } | Condition::Review { .. } => Phase::Check,
    }
}
fn finished(d: &mut Domain, env: &Env<Limits>, number: u64, made: Made, found: bool, out: &mut Queue<Request>) {
    finish(d, env, number, Outcome::Made { made, found }, out);
}
fn finish(d: &mut Domain, env: &Env<Limits>, number: u64, outcome: Outcome, out: &mut Queue<Request>) {
    let w = d.outbox.entries.remove(&number).expect("settled entry lives");
    match outcome {
        Outcome::Made { made, .. } | Outcome::Raced { made, .. } => {
            crate::keep::echo::made(d, env, &w.entry, made, out);
        }
        Outcome::Failed(_) | Outcome::Uncertain | Outcome::Queued | Outcome::Held | Outcome::Withdrawn => {}
    }
    d.alarms.cancel(Alarm::Entry(number));
    out.push(Request::Outcome { entry: number, task: w.entry.task, outcome });
}
fn next(d: &mut Domain, number: u64, phase: Phase) {
    d.outbox.entries.get_mut(&number).expect("entry remains").state = State::Due(phase);
}
fn wait(d: &mut Domain, number: u64, phase: Phase, until: Time) {
    let w = d.outbox.entries.get_mut(&number).expect("entry remains");
    if phase == Phase::Queued {
        w.look.due(until);
    }
    w.state = State::Waiting(phase);
    d.alarms.arm(Alarm::Entry(number), until).expect("one alarm per entry fits");
}
fn is_set(write: &Write) -> bool {
    match write {
        Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Status { .. } => true,
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => false,
    }
}
fn key(write: &Write) -> Option<&[u8]> {
    match write {
        Write::CreateIssue { key, .. } | Write::Post { key, .. } | Write::Review { key, .. } => Some(key),
        Write::OpenPull { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::Status { .. }
        | Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => None,
    }
}
fn same_key(value: Option<&[u8]>, expected: &[u8]) -> bool {
    match value {
        Some(value) => value == expected,
        None => false,
    }
}

fn eligible(o: &Outbox, keep: &crate::keep::Keep, number: u64, writing: &Writing) -> bool {
    for (&other, previous) in &o.entries {
        if other >= number {
            break;
        }
        if previous.lane == writing.lane {
            return false;
        }
    }
    match writing.state {
        State::Due(Phase::Make | Phase::Find { .. }) => crate::keep::echo::echo_room(keep, &writing.entry),
        State::Due(_) => true,
        State::Busy(_) | State::Waiting(_) => false,
    }
}
pub(crate) fn echo(d: &Domain, repository: Repository, key: &[u8]) -> bool {
    for (_, writing) in &d.outbox.entries {
        if writing.entry.repository != repository {
            continue;
        }
        match &writing.entry.effect.write {
            Write::CreateIssue { key: own, .. } | Write::Post { key: own, .. } | Write::Review { key: own, .. } => {
                if **own == *key {
                    return true;
                }
            }
            Write::OpenPull { .. }
            | Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Merge { .. }
            | Write::Update { .. }
            | Write::Status { .. }
            | Write::CreateBranch { .. }
            | Write::Dispatch { .. }
            | Write::Rerun { .. }
            | Write::DeleteBranch { .. } => {}
        }
    }
    false
}

fn is_merge(write: &Write) -> bool {
    match write {
        Write::Merge { .. } => true,
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Update { .. }
        | Write::Status { .. }
        | Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => false,
    }
}
