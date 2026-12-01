//! Connector-owned fresh reads and never-sent writes ride a forge away
//! (temper/docs/design/domain/forge/keeping-up.md, 5). The forge-wide outage
//! history and the owners' retry state are both volatile.
use super::read_line::{self, Waiter};
use super::{Domain, Env, Handoff, Limits, Request, Topic, erase_flight, save_entry_progress};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::waits::{Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_forge::api::{Answer, Error, Op, Read, Repository};
use skein_forge_client::{Event, Outcome};
use skein_lib::{Duration, List, Map, Queue, Set, Time, Token, Wall};
use temper_client_protocol_wire::waits::THING_FORGE;

const OUTAGES: u32 = 32;

#[derive(Clone, Copy, Hash, Debug)]
struct Stamp {
    now: Time,
    wall: Wall,
}

impl Stamp {
    fn at(env: &Env<Limits>) -> Self {
        Self { now: env.now, wall: env.wall }
    }
}

#[derive(Clone, Copy, Hash, Debug)]
struct Span {
    start: Stamp,
    end: Stamp,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cause {
    Away,
    Disconnected,
}

/// A forge-wide history independent of the owners riding its outage.
#[derive(Hash, Debug)]
pub(super) struct Record {
    current: Option<(Stamp, Cause)>,
    ended: List<Span>,
}

impl Record {
    fn new() -> Self {
        Self { current: None, ended: List::with_capacity(OUTAGES) }
    }

    fn start(&mut self, at: Stamp, cause: Cause) -> bool {
        if let Some((_, held)) = &mut self.current {
            // An in-flight answer cannot restore access after a connection loss.
            if cause == Cause::Disconnected {
                *held = cause;
            }
            return false;
        }
        if self.ended.room() == 0 {
            let first = *self.ended.get(0).expect("full outage history");
            let second = self.ended.get_mut(1).expect("second oldest outage");
            second.start.now = first.start.now;
            second.start.wall = first.start.wall.min(second.start.wall);
            second.end.wall = first.end.wall.max(second.end.wall);
            for index in 1..OUTAGES {
                let span = *self.ended.get(index).expect("full outage history");
                *self.ended.get_mut(index.saturating_sub(1)).expect("previous slot") = span;
            }
            self.ended.truncate(OUTAGES.saturating_sub(1));
        }
        self.current = Some((at, cause));
        true
    }
}

/// The start of this forge's current outage, monotonic and wall.
pub(crate) fn since(d: &Domain, forge: u16) -> Option<(Time, Wall)> {
    let (start, _) = d.outages.get(&forge)?.current?;
    Some((start.now, start.wall))
}

/// The overlap with `from..to` on the monotonic clock, including any current outage.
pub(crate) fn within(d: &Domain, forge: u16, from: Time, to: Time) -> Duration {
    overlap(d, forge, from.as_nanos(), to.as_nanos(), false)
}

/// The overlap with `from..to` on the wall clock, including any current outage.
pub(crate) fn within_wall(d: &Domain, forge: u16, from: Wall, to: Wall) -> Duration {
    overlap(d, forge, from.as_nanos(), to.as_nanos(), true)
}

/// The time an execution clock should skip since its last reading.
pub(crate) fn execution_gap(
    d: &Domain,
    forge: u16,
    clock: Option<temper_engine_domain_forge_change::Clock>,
    now: Wall,
) -> Duration {
    match clock {
        Some(clock) => within_wall(d, forge, clock.at, now),
        None => Duration::ZERO,
    }
}

/// A wall-clock figure has no deadline during an outage. Otherwise all
/// recorded spans have ended, so count their full overlap after `start`.
pub(crate) fn wall_bound(d: &Domain, forge: u16, start: Wall, figure: Duration) -> Option<Wall> {
    if since(d, forge).is_some() {
        return None;
    }
    let gap = within_wall(d, forge, start, Wall::from_nanos(u64::MAX));
    Some(crate::waits::step_bound(crate::waits::step_bound(start, figure), gap))
}

/// A running clock's deadline, shifted by the outage time since it began.
/// With no current outage, sampling at the last outage end gives the same gap as now.
pub(crate) fn running_bound(d: &Domain, forge: u16, from: Time, at: Time) -> Option<Time> {
    let Some(record) = d.outages.get(&forge) else { return Some(at) };
    if record.current.is_some() {
        return None;
    }
    let Some(last) = record.ended.as_slice().last() else { return Some(at) };
    Some(at.saturating_add(within(d, forge, from, last.end.now)))
}

fn overlap(d: &Domain, forge: u16, from: u64, to: u64, wall: bool) -> Duration {
    let Some(record) = d.outages.get(&forge) else { return Duration::ZERO };
    let mut nanos = 0_u64;
    for span in &record.ended {
        let (start, end) = if wall {
            (span.start.wall.as_nanos(), span.end.wall.as_nanos())
        } else {
            (span.start.now.as_nanos(), span.end.now.as_nanos())
        };
        nanos = nanos.saturating_add(end.min(to).saturating_sub(start.max(from)));
    }
    if let Some((start, _)) = record.current {
        let start = if wall { start.wall.as_nanos() } else { start.now.as_nanos() };
        nanos = nanos.saturating_add(to.saturating_sub(start.max(from)));
    }
    Duration::from_nanos(nanos)
}

/// The part of this outage that overlaps a clock already in progress.
pub(super) fn gap(since: Wall, start: Wall, end: Wall) -> Duration {
    Duration::from_nanos(end.as_nanos().saturating_sub(start.max(since).as_nanos()))
}

/// A procedure's wait behind the forge's current outage (temper/docs/design/domain/forge/waits.md, 2).
pub(crate) fn behind(d: &Domain, forge: u16, step: u32, own: Wall) -> Option<Reported> {
    let (_, start) = since(d, forge)?;
    Some(behind_since(forge, step, start.max(own)))
}

pub(crate) fn behind_since(forge: u16, step: u32, since: Wall) -> Reported {
    let mut things = List::with_capacity(1);
    things.push(Thing { what: THING_FORGE, number: u64::from(forge), owner: None }).expect("one forge");
    Reported {
        kind: WaitKind::Step,
        object: WaitObject::Procedure { step, things },
        since,
        bound: ReportedBound::None(Unbounded::Outage),
    }
}

fn start(d: &mut Domain, env: &Env<Limits>, forge: u16, cause: Cause) {
    if d.forge_ended(forge) {
        return;
    }
    if !d.outages.contains_key(&forge) {
        d.outages.insert(forge, Record::new()).expect("one record per kept forge");
    }
    let record = d.outages.get_mut(&forge).expect("outage record for this forge");
    if record.start(Stamp::at(env), cause) {
        crate::waits::outage_edge(d, forge);
    }
}

fn end(d: &mut Domain, env: &Env<Limits>, forge: u16, cause: Option<Cause>, out: &mut Queue<Request>) {
    let Some(record) = d.outages.get_mut(&forge) else { return };
    let Some((start, held)) = record.current else { return };
    if cause.is_some() && cause != Some(held) {
        return;
    }
    record.current = None;
    record.ended.push(Span { start, end: Stamp::at(env) }).expect("the current outage's slot");
    super::resume_changes_after_outage(d, env, forge, start.wall, out);
    crate::waits::outage_edge(d, forge);
}

pub(super) fn away(d: &mut Domain, env: &Env<Limits>, forge: u16) {
    if d.connection(forge) != crate::Connection::Connecting {
        start(d, env, forge, Cause::Away);
    }
}

pub(super) fn not_connected(d: &mut Domain, env: &Env<Limits>, forge: u16) {
    if d.connection(forge) != crate::Connection::Connecting {
        start(d, env, forge, Cause::Disconnected);
    }
}

pub(super) fn connection(
    d: &mut Domain,
    env: &Env<Limits>,
    forge: u16,
    next: &crate::Connection,
    was_available: bool,
    out: &mut Queue<Request>,
) {
    match next {
        crate::Connection::Connecting => end(d, env, forge, None, out),
        crate::Connection::Connected { .. } => {
            end(d, env, forge, Some(Cause::Disconnected), out);
            if let Some(active) = &mut d.outage {
                let mut ready = List::with_capacity(active.writes.len());
                for (number, retry) in &active.writes {
                    if retry.access
                        && let Some(row) = d.entries.get(number)
                        && row.entry.repository.forge == forge
                    {
                        ready.push(*number).expect("bounded recommits");
                    }
                }
                for number in ready.into_boxed() {
                    let retry = active.writes.get_mut(&number).expect("recommit waiting for connection");
                    retry.access = false;
                    retry.wait.at = Some(env.now);
                }
            }
        }
        crate::Connection::NotConnected
        | crate::Connection::NotSetUp
        | crate::Connection::SettingUp { .. }
        | crate::Connection::SetUpFailed { .. }
        | crate::Connection::Stopped { .. } => {
            if was_available {
                start(d, env, forge, Cause::Disconnected);
            }
        }
    }
}

/// One re-ask's growing wait, reset by retiring it on an answer.
#[derive(Hash, Debug)]
struct Wait {
    delay: Duration,
    at: Option<Time>,
}
impl Wait {
    fn new(limits: &Limits) -> Self {
        Self { delay: limits.client.backoff, at: None }
    }
    fn again(&mut self, env: &Env<Limits>, grow: bool) {
        self.at = Some(env.now.saturating_add(self.delay));
        if grow {
            self.delay = self.delay.saturating_add(self.delay).min(env.limits.client.slow);
        }
    }
}
#[derive(Hash, Debug)]
struct Reading {
    repository: Repository,
    read: Read,
    wait: Wait,
    outage: bool,
    retry: bool,
}
#[derive(Hash, Debug)]
struct WriteRetry {
    wait: Wait,
    access: bool,
}
#[derive(Hash, Debug)]
pub(super) struct State {
    // Their owners bound these maps: one row per pending read or outbox entry.
    reads: Map<Token, Reading>,
    writes: Map<u64, WriteRetry>,
    calls: Map<Token, (Repository, bool)>,
    away: Set<u16>,
    back: Set<u16>,
}
impl State {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            reads: Map::uncapped(),
            writes: Map::with_capacity(limits.entries),
            calls: Map::with_capacity(limits.client.calls),
            away: Set::with_capacity(limits.forges),
            back: Set::with_capacity(limits.forges),
        }
    }
    pub(super) fn raise(&mut self, entries: u32) {
        self.writes.raise(entries);
    }
    pub(super) fn deadline(&self) -> Option<Time> {
        let mut next = None;
        for (_, reading) in &self.reads {
            if let Some(at) = reading.wait.at {
                next = Some(match next {
                    Some(old) => at.min(old),
                    None => at,
                });
            }
        }
        for (_, retry) in &self.writes {
            if let Some(at) = retry.wait.at {
                next = Some(match next {
                    Some(old) => at.min(old),
                    None => at,
                });
            }
        }
        next
    }
    pub(super) fn forget_entry(&mut self, entry: u64) {
        self.writes.remove(&entry);
    }
    pub(super) fn recommitted(&self, entry: u64) -> bool {
        self.writes.contains_key(&entry)
    }
    pub(super) fn called(&mut self, call: Token, repository: Repository, op: &Op) {
        let write = match op {
            Op::Write(_) => true,
            Op::Read(_) => false,
        };
        self.calls.insert(call, (repository, write)).expect("one row per client call");
    }
    pub(super) fn observed(&mut self, forge: u16, outage: bool) {
        if outage {
            self.away.insert(forge).expect("one mark per forge");
        } else if self.away.remove(&forge) {
            self.back.insert(forge).expect("one recovery per forge");
        }
    }
}

impl Domain {
    /// The current outage's wall start, for the worlds' inspection adapter
    /// (temper/docs/design/domain/forge/keeping-up.md, 5).
    #[must_use]
    pub fn inspection_outage(&self, forge: u16) -> Option<Wall> {
        let (_, wall) = since(self, forge)?;
        Some(wall)
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_retry_readers(&self) -> Box<[Token]> {
        let Some(state) = &self.outage else { return Box::new([]) };
        let mut readers = List::with_capacity(state.reads.len());
        for (owner, _) in &state.reads {
            readers.push(*owner).expect("counted read retries");
        }
        readers.into_boxed()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_read_retry(&self, owner: Token) -> Option<Time> {
        self.outage.as_ref()?.reads.get(&owner)?.wait.at
    }
}

// A passive restored owner allocates no retry bookkeeping. The forge-wide
// record lives beside it on Domain, and grows only as outages are observed.
fn activate(d: &mut Domain, limits: &Limits) {
    if d.outage.is_none() {
        d.outage = Some(Box::new(State::new(limits)));
    }
}
fn state(d: &mut Domain) -> &mut State {
    d.outage.as_mut().expect("active outage bookkeeping")
}
pub(super) fn deadline(d: &Domain) -> Option<Time> {
    match &d.outage {
        Some(state) => state.deadline(),
        None => None,
    }
}
/// An explicit unavailable answer exempts this read until it answers again.
pub(crate) fn reading(d: &Domain, owner: Token) -> bool {
    let Some(state) = &d.outage else { return false };
    match state.reads.get(&owner) {
        Some(reading) => reading.outage,
        None => false,
    }
}

pub(super) fn recommitted(d: &Domain, entry: u64) -> bool {
    match &d.outage {
        Some(state) => state.recommitted(entry),
        None => false,
    }
}
pub(crate) fn forget_read(d: &mut Domain, owner: Token) {
    if let Some(active) = &mut d.outage {
        active.reads.remove(&owner);
    }
}

pub(super) fn forget_entry(d: &mut Domain, entry: u64) {
    if let Some(state) = &mut d.outage {
        state.forget_entry(entry);
    }
}
pub(super) fn called(d: &mut Domain, env: &Env<Limits>, call: Token, repository: Repository, op: &Op) {
    activate(d, &env.limits);
    state(d).called(call, repository, op);
}
pub(super) fn observed(d: &mut Domain, env: &Env<Limits>, forge: u16, unavailable: bool) {
    activate(d, &env.limits);
    state(d).observed(forge, unavailable);
}

fn riding(d: &Domain, owner: Token) -> bool {
    d.steps.contains_key(&owner)
        || d.lost.contains_key(&owner)
        || d.pending_ci.contains_key(&owner)
        || d.landing.pending.contains_key(&owner)
        || d.tier_ops.reads.contains_key(&owner)
        || d.follow_reads.contains_key(&owner)
        || d.closing.selection_reads.contains_key(&owner)
        || crate::unmade::reader(d, owner).is_some()
}
/// Remember the exact fresh read, not a reconstruction from facts that may move.
pub(super) fn track(d: &mut Domain, env: &Env<Limits>, event: &Event, out: &mut Queue<Request>) {
    match event {
        Event::Read { owner, repository, read } => {
            activate(d, &env.limits);
            let retry = riding(d, *owner);
            state(d)
                .reads
                .insert(
                    *owner,
                    Reading {
                        repository: *repository,
                        read: read.clone(),
                        wait: Wait::new(&env.limits),
                        outage: false,
                        retry,
                    },
                )
                .expect("one row per caller-owned read");
        }
        Event::Answered { call, result, .. } => {
            let Some(state) = &mut d.outage else { return };
            let Some((repository, write)) = state.calls.remove(call) else { return };
            if write && *result == Err(Error::Timeout) {
                // A sent write's Timeout is an uncertain ending, not a blind retry.
                observed(d, env, repository.forge, true);
                away(d, env, repository.forge);
            }
            match result {
                Err(Error::NotConnected) => {
                    not_connected(d, env, repository.forge);
                }
                Err(Error::Unavailable | Error::Timeout) => {
                    if d.client.keeping_call(*call) {
                        away(d, env, repository.forge);
                    }
                }
                Err(Error::NotInstalled | Error::Busy) => {}
                Ok(_)
                | Err(
                    Error::RateLimited { .. }
                    | Error::Forbidden
                    | Error::Missing
                    | Error::MissingJob
                    | Error::TooLarge(_)
                    | Error::Empty
                    | Error::Full
                    | Error::Exists
                    | Error::NothingToMerge
                    | Error::Closed
                    | Error::Stale
                    | Error::BaseMoved { .. }
                    | Error::Conflict
                    | Error::Protected
                    | Error::Refused
                    | Error::InvalidAnswer,
                ) => {
                    observed(d, env, repository.forge, false);
                    end(d, env, repository.forge, Some(Cause::Away), out);
                }
            }
        }
        Event::Settle
        | Event::Keep { .. }
        | Event::Hint { .. }
        | Event::Pushed { .. }
        | Event::Fence { .. }
        | Event::Make { .. }
        | Event::Remake { .. }
        | Event::Withdraw { .. }
        | Event::Restore { .. }
        | Event::Restored { .. }
        | Event::ReadAfresh
        | Event::SettleOutbox => {}
    }
}
/// An outage has no terminal at the procedure boundary. Its pending row stays put.
pub(super) fn read_ended(d: &mut Domain, env: &Env<Limits>, owner: Token, result: &Result<Answer, Error>) -> bool {
    let Some(active) = &mut d.outage else { return false };
    let Some(mut reading) = active.reads.remove(&owner) else { return false };
    let outage = match result {
        Err(Error::Unavailable | Error::Timeout) => true,
        Ok(_)
        | Err(
            Error::RateLimited { .. }
            | Error::Forbidden
            | Error::Missing
            | Error::MissingJob
            | Error::TooLarge(_)
            | Error::Empty
            | Error::Full
            | Error::Exists
            | Error::NothingToMerge
            | Error::Closed
            | Error::Stale
            | Error::BaseMoved { .. }
            | Error::Conflict
            | Error::Protected
            | Error::Refused
            | Error::InvalidAnswer
            | Error::NotConnected
            | Error::NotInstalled
            | Error::Busy,
        ) => false,
    };
    if outage {
        observed(d, env, reading.repository.forge, true);
        away(d, env, reading.repository.forge);
    }
    if *result == Err(Error::Busy) && reading.outage && line_waiter(d, owner).is_some() && !d.stopping {
        // The read is still at the head. Preserve its outage backoff, but
        // leave the next admission attempt to the read line.
        state(d).reads.insert(owner, reading).expect("retains its pending read");
        return false;
    }
    let capacity = *result == Err(Error::Busy) && (reading.outage || d.pending_ci.contains_key(&owner));
    if !d.stopping && reading.retry && riding(d, owner) && (outage || capacity) {
        reading.outage |= outage;
        reading.wait.again(env, outage);
        state(d).reads.insert(owner, reading).expect("retains its pending read");
        return true;
    }
    false
}

/// Keep the existing entry number and effect identity. Only a failed,
/// unavailable entry is known never sent; a taking make retains any attempt
/// it must find again.
pub(super) fn outcome(
    d: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    outcome: Outcome,
    out: &mut Queue<Request>,
) -> bool {
    if outcome == Outcome::Failed(Error::Unavailable) || outcome == Outcome::Failed(Error::Timeout) {
        activate(d, &env.limits);
    }
    let Some(active) = &mut d.outage else { return false };
    // Owners may veto or cancel an unsent entry without a client outcome.
    let mut retired = List::with_capacity(active.writes.len());
    for (entry, _) in &active.writes {
        if !d.entries.contains_key(entry) {
            retired.push(*entry).expect("one wait per entry");
        }
    }
    for entry in retired.into_boxed() {
        active.writes.remove(&entry);
    }
    let Some(row) = d.entries.get(&number) else { return false };
    if outcome == Outcome::Failed(Error::Timeout) {
        active.observed(row.entry.repository.forge, true);
    }
    let taking = match d.changes.get(&row.entry.task) {
        Some(change) => super::taking::active(&change.change.state),
        None => false,
    };
    let unavailable = outcome == Outcome::Failed(Error::Unavailable);
    let access = taking && outcome == Outcome::Failed(Error::NotConnected);
    let retry = unavailable || access || taking && outcome == Outcome::Failed(Error::Timeout);
    if !retry || d.stopping {
        if outcome != Outcome::Uncertain && outcome != Outcome::Queued {
            active.writes.remove(&number);
        }
        return false;
    }
    let mut entry = row.entry.clone();
    if !access {
        active.observed(entry.repository.forge, true);
    }
    entry.start = None;
    if unavailable {
        entry.attempt = None;
    }
    entry.failures = 0;
    entry.queued = false;
    if !active.writes.contains_key(&number) {
        active
            .writes
            .insert(number, WriteRetry { wait: Wait::new(&env.limits), access })
            .expect("one wait per retained entry");
    }
    let retry = active.writes.get_mut(&number).expect("retained write wait");
    retry.access = access;
    if access {
        retry.wait.at = None;
    } else {
        retry.wait.again(env, true);
    }
    erase_flight(d, entry.task, number, out);
    save_entry_progress(d, entry, None, out);
    true
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(active) = &mut d.outage else { return };
    let mut due = None;
    for (token, reading) in &active.reads {
        if let Some(at) = reading.wait.at
            && at <= env.now
        {
            due = Some(*token);
            break;
        }
    }
    if let Some(owner) = due {
        if !riding(d, owner) {
            state(d).reads.remove(&owner);
        } else if let Some(waiter) = line_waiter(d, owner) {
            state(d).reads.get_mut(&owner).expect("due pending read").wait.at = None;
            match waiter {
                Waiter::Lost(owner) => {
                    d.lost.get_mut(&owner).expect("due lost read").state = super::LostReadState::WaitingForRoom;
                    read_line::join(d, waiter, env.now, out);
                }
                Waiter::Landing(owner) => crate::landing::wait_in_line(d, owner, env.now, out),
                Waiter::Making(_)
                | Waiter::Brief(_)
                | Waiter::Document(_)
                | Waiter::Closer(_)
                | Waiter::Capabilities(_) => {
                    unreachable!("outage-owned readers");
                }
            }
            d.read_line.wake();
        } else {
            ask(d, env, owner, out);
        }
    }
    let Some(active) = &mut d.outage else { return };
    let mut entry = None;
    for (number, retry) in &active.writes {
        if let Some(at) = retry.wait.at
            && at <= env.now
        {
            entry = Some(*number);
            break;
        }
    }
    if let Some(number) = entry {
        active.writes.get_mut(&number).expect("due write").wait.at = None;
        if let Some(row) = d.entries.get_mut(&number) {
            row.handoff = Handoff::Uncommitted;
            let entry = row.entry.clone();
            // Ordinary durable fence: only Committed may hand it to Remake.
            save_entry_progress(d, entry, Some(number), out);
        } else {
            active.writes.remove(&number);
        }
    }
}

fn line_waiter(d: &Domain, owner: Token) -> Option<Waiter> {
    if d.lost.contains_key(&owner) {
        Some(Waiter::Lost(owner))
    } else if crate::landing::gather_read(d, owner) {
        Some(Waiter::Landing(owner))
    } else {
        None
    }
}

pub(super) fn ask_line(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) -> bool {
    if !reading(d, owner) || !riding(d, owner) {
        return false;
    }
    if let Some(lost) = d.lost.get_mut(&owner) {
        lost.state = super::LostReadState::Asked;
    } else {
        crate::landing::asking(d, owner);
    }
    ask(d, env, owner, out);
    true
}

fn ask(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let reading = state(d).reads.get_mut(&owner).expect("due pending read");
    reading.wait.at = None;
    let event = Event::Read { owner, repository: reading.repository, read: reading.read.clone() };
    // Do not track again: the same read keeps its wait and outage span.
    super::client_step(d, env, event, out);
}

pub(super) fn refresh(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if d.stopping {
        return;
    }
    let Some(active) = &mut d.outage else { return };
    let back = core::mem::replace(&mut active.back, Set::with_capacity(env.limits.forges));
    let mut heads = Set::with_capacity(env.limits.subscriptions);
    for (_, subscriber) in &d.subscriptions {
        match &subscriber.topic {
            Topic::Ci { repository, head } if back.contains(&repository.forge) => {
                heads.insert((*repository, *head)).expect("one head per CI subscription");
            }
            Topic::Ci { .. }
            | Topic::Landings { .. }
            | Topic::Pull { .. }
            | Topic::Participation { .. }
            | Topic::Findings { .. }
            | Topic::Copy { .. }
            | Topic::Documents { .. } => {}
        }
    }
    for (repository, head) in &heads {
        let mut older = None;
        for (owner, pending) in &d.pending_ci {
            if pending.repository == *repository && pending.head == *head {
                older = Some(*owner);
                break;
            }
        }
        if let Some(owner) = older {
            // A pre-recovery read may carry an older snapshot. Let it finish,
            // then ask afresh rather than accepting it as the recovery pass.
            d.pending_ci.get_mut(&owner).expect("pending CI read").refresh = true;
        } else {
            super::ci_refresh(d, env, *repository, *head, out);
        }
    }
}

pub(super) fn retire(d: &mut Domain, forge: u16) {
    d.outages.remove(&forge);
    let Some(active) = &mut d.outage else { return };
    let mut reads = List::with_capacity(active.reads.len());
    for (owner, reading) in &active.reads {
        if reading.repository.forge == forge {
            reads.push(*owner).expect("retained read count");
        }
    }
    for owner in reads.into_boxed() {
        active.reads.remove(&owner);
    }
    active.away.remove(&forge);
    active.back.remove(&forge);
}

pub(super) fn release_repository(d: &mut Domain, repository: Repository) {
    let Some(active) = &mut d.outage else { return };
    let mut keys = List::with_capacity(active.reads.len());
    for (key, row) in &active.reads {
        if row.repository == repository {
            keys.push(*key).expect("bounded reads");
        }
    }
    for key in keys.into_boxed() {
        let _row = active.reads.remove(&key).expect("collected reads");
    }
    let mut calls = List::with_capacity(active.calls.len());
    for (call, (owner, _)) in &active.calls {
        if *owner == repository {
            calls.push(*call).expect("bounded outage calls");
        }
    }
    for call in calls.into_boxed() {
        active.calls.remove(&call);
    }
}
