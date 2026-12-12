//! Request accounting and retry scheduling (forge/client.md, section 6).
//!
//! Calls retain four priority queues, in-flight tokens and rate windows;
//! they know neither tasks nor provider history. `queue` admits a logical
//! call, `send` emits one request, and `answered` settles the cost its answer reports.
//! Queued → Out → Closed on success or permanent failure; a transient
//! failure moves Out → Waiting → Queued. A rate refusal holds every class
//! until reset without completing the logical read twice.
use crate::domain::{Alarm, Domain};
use crate::{Fact, Limits, Priority, Request, bounds};
use alloc::boxed::Box;
use skein_forge::api::{self, Answer, Error, Op, Repository};
use skein_lib::{Duration, Env, Id, List, Map, Queue, Slab, Time, Token, Wall};

#[derive(Hash, Debug)]
pub(crate) struct Call {
    admitted: u64,
    owner: Owner,
    repository: Repository,
    op: Op,
    priority: Priority,
    state: State,
    window: Time,
    failures: u32,
    joinable: bool,
    askers: Queue<Id<Call>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Owner {
    Read(Token),
    Entry(u64),
    Resource(crate::Resource),
    Repository(Repository),
}
/// A slab holder, without any write content (forge/client.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Holder {
    pub owner: Owner,
    pub repository: Repository,
    pub call: Holding,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Holding {
    Read(api::Read),
    Write,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum State {
    Queued,
    Out,
    Waiting,
    Closed,
    Joined,
}
#[derive(Hash, Debug)]
pub(crate) struct Calls {
    slab: Slab<Call>,
    flights: Map<Token, Id<Call>>,
    sequence: u64,
    admissions: u64,
    fresh: Queue<Id<Call>>,
    write: Queue<Id<Call>>,
    keep: Queue<Id<Call>>,
    slow: Queue<Id<Call>>,
    budget: Budget,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Budget {
    left: u32,
    ceiling: u32,
    capped: Option<Time>,
    ends: Time,
    first: u32,
    spent: bool,
    reset: Option<Time>,
}
impl Domain {
    /// Whether an outstanding call belongs to keeping up, whose read errors
    /// go to its poll backoff rather than the fresh reader's attempts
    /// (skein/docs/design/forge/client.md, 4 and 5).
    #[must_use]
    pub fn keeping_call(&self, token: Token) -> bool {
        let Some(id) = self.calls.flights.get(&token) else { return false };
        let call = self.calls.slab.get(*id).expect("an in-flight call remains");
        match call.owner {
            Owner::Resource(_) | Owner::Repository(_) => true,
            Owner::Read(_) | Owner::Entry(_) => false,
        }
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_call_capacity(&self) -> u32 {
        self.calls.slab.capacity()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_calls(&self) -> Box<[u64]> {
        let mut keys = List::with_capacity(self.calls.slab.len());
        for (_, call) in &self.calls.slab {
            keys.push(call.admitted).expect("counted calls");
        }
        keys.into_boxed()
    }

    /// Each call's admission number, owner and whether it has answered, in slab order.
    #[must_use]
    pub fn inspection_call_facts(&self) -> Box<[(u64, &Owner, bool)]> {
        let mut facts = List::with_capacity(self.calls.slab.len());
        for (_, call) in &self.calls.slab {
            facts.push((call.admitted, &call.owner, call.state == State::Closed)).expect("counted calls");
        }
        facts.into_boxed()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_call_owner(&self, number: u64) -> Option<&Owner> {
        for (_, call) in &self.calls.slab {
            if call.admitted == number {
                return Some(&call.owner);
            }
        }
        None
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_answered_call(&self, number: u64) -> bool {
        for (_, call) in &self.calls.slab {
            if call.admitted == number {
                return call.state == State::Closed;
            }
        }
        false
    }
}

impl Calls {
    pub(crate) fn new(l: &Limits) -> Calls {
        Calls {
            slab: Slab::with_capacity(l.pending),
            flights: Map::with_capacity(l.calls),
            sequence: 0,
            admissions: 0,
            fresh: Queue::with_capacity(l.pending),
            write: Queue::with_capacity(l.pending),
            keep: Queue::with_capacity(l.pending),
            slow: Queue::with_capacity(l.pending),
            budget: Budget {
                left: 0,
                ceiling: l.rate,
                capped: None,
                ends: Time::ZERO,
                first: 0,
                spent: false,
                reset: None,
            },
        }
    }
    pub(crate) const fn stamp(&self) -> u64 {
        self.sequence
    }
    pub(crate) fn is_full(&self) -> bool {
        self.slab.is_full()
    }
    pub(crate) fn holders(&self) -> Box<[Holder]> {
        let mut ordered = Map::with_capacity(self.slab.len());
        for (id, call) in &self.slab {
            ordered.insert(call.admitted, id).expect("one holder per admitted call");
        }
        let mut holders = List::with_capacity(ordered.len());
        for (_, id) in &ordered {
            let call = self.slab.get(*id).expect("queried holder remains");
            let holding = match &call.op {
                Op::Read(read) => Holding::Read(read.clone()),
                Op::Write(_) => Holding::Write,
            };
            holders
                .push(Holder { owner: call.owner.clone(), repository: call.repository, call: holding })
                .expect("counted holders");
        }
        holders.into_boxed()
    }
    fn admit(&mut self) -> u64 {
        self.admissions = self.admissions.checked_add(1).expect("admission numbers fit in a process");
        self.admissions
    }
    pub(crate) fn is_held(&self, now: Time) -> bool {
        (self.budget.spent && now < self.budget.ends)
            || match self.budget.reset {
                Some(reset) => now < reset,
                None => false,
            }
    }
    pub(crate) fn is_ready(&self) -> bool {
        let queued = !(self.fresh.is_empty() && self.write.is_empty() && self.keep.is_empty() && self.slow.is_empty());
        queued && !self.budget.spent && self.budget.reset.is_none() && self.flights.len() < self.flights.capacity()
    }
    pub(crate) fn reclaim(&mut self) {
        self.slab.reclaim();
    }
    #[cfg(test)]
    pub(crate) const fn remaining(&self) -> (u32, u32) {
        (self.budget.left, self.budget.first)
    }
}
/// Caller has checked operation size and admission before entering.
pub(crate) fn queue(c: &mut Calls, owner: Owner, repository: Repository, op: Op, priority: Priority) {
    let admitted = c.admit();
    let call = Call {
        admitted,
        owner,
        repository,
        op,
        priority,
        state: State::Queued,
        window: Time::ZERO,
        failures: 0,
        joinable: false,
        askers: Queue::uncapped(),
    };
    let id = c.slab.insert(call).expect("one admitted call fits");
    queued(c, id, priority);
}
fn shared_resource(op: &Op) -> Option<crate::What> {
    use api::Read;
    let read = match op {
        Op::Read(read) => read,
        Op::Write(_) => return None,
    };
    match read {
        Read::Branch { branch } => Some(crate::What::Branch(branch.clone())),
        Read::Pull { number, .. } => Some(crate::What::Pull(*number)),
        Read::Item { number, .. } => Some(crate::What::Issue(*number)),
        Read::Locate { .. }
        | Read::Items { .. }
        | Read::PullFor { .. }
        | Read::Reviews { .. }
        | Read::Statuses { .. }
        | Read::Remarks { .. }
        | Read::Branches { .. }
        | Read::PullFiles { .. }
        | Read::Compare { .. }
        | Read::Checks { .. }
        | Read::JobState { .. }
        | Read::Job { .. }
        | Read::File { .. }
        | Read::Protection { .. }
        | Read::Settings
        | Read::Collaborators { .. }
        | Read::Permission { .. }
        | Read::Runs { .. }
        | Read::Run { .. }
        | Read::Tree { .. }
        | Read::Artifact { .. }
        | Read::Commits { .. }
        | Read::Ref { .. }
        | Read::History { .. } => None,
    }
}
/// Each admitted asker occupies a slot, even when its request is shared (client.md, 5).
pub(crate) fn fresh(c: &mut Calls, owner: Token, repository: Repository, read: api::Read) {
    let op = Op::Read(read);
    let shareable = shared_resource(&op).is_some();
    let mut shared = None;
    if shareable {
        for (id, call) in &c.slab {
            if call.repository != repository || call.op != op || call.priority != Priority::Fresh {
                continue;
            }
            if let Owner::Read(_) = call.owner {
                match call.state {
                    State::Queued => shared = Some(id),
                    State::Out if call.joinable => shared = Some(id),
                    State::Out | State::Waiting | State::Closed | State::Joined => {}
                }
                if shared.is_some() {
                    break;
                }
            }
        }
    }
    if let Some(id) = shared {
        let admitted = c.admit();
        let asker = c
            .slab
            .insert(Call {
                admitted,
                owner: Owner::Read(owner),
                repository,
                op,
                priority: Priority::Fresh,
                state: State::Joined,
                window: Time::ZERO,
                failures: 0,
                joinable: false,
                askers: Queue::uncapped(),
            })
            .expect("admitted asker fits");
        c.slab.get_mut(id).expect("shared call remains").askers.push(asker);
    } else {
        queue(c, Owner::Read(owner), repository, op, Priority::Fresh);
    }
}
/// Only outstanding calls need a freshness fence. Queued calls will be sent
/// after the event; retries establish a new fence at their next send.
fn invalidate_repository(c: &mut Calls, repository: Repository) {
    for (_, id) in &c.flights {
        let call = c.slab.get_mut(*id).expect("flight remains");
        if call.repository == repository {
            call.joinable = false;
        }
    }
}
pub(crate) fn pushed(c: &mut Calls, resource: &crate::Resource) {
    for (_, id) in &c.flights {
        let call = c.slab.get_mut(*id).expect("flight remains");
        if call.repository == resource.repository
            && let Op::Read(api::Read::Branch { branch }) = &call.op
            && let crate::What::Branch(name) = &resource.what
            && branch == name
        {
            call.joinable = false;
        }
    }
}
pub(crate) fn hinted(c: &mut Calls, keep: &crate::keep::Keep, hint: &api::Hint) {
    for (_, id) in &c.flights {
        let call = c.slab.get_mut(*id).expect("flight remains");
        if call.repository != hint.repository {
            continue;
        }
        let affected = match shared_resource(&call.op) {
            Some(what) => crate::keep::poll::affects_fresh(
                keep,
                &crate::Resource { repository: call.repository, what },
                &hint.change,
            ),
            None => false,
        };
        if affected {
            call.joinable = false;
        }
    }
}
fn queued(c: &mut Calls, id: Id<Call>, priority: Priority) {
    let queue = match priority {
        Priority::Fresh => &mut c.fresh,
        Priority::Write => &mut c.write,
        Priority::Keep => &mut c.keep,
        Priority::Slow => &mut c.slow,
    };
    queue.push(id);
}
/// Remove a call which has not been emitted. An outstanding peer request is
/// never cancelled here: its one terminal still belongs to its owner.
pub(crate) fn cancel_entry(c: &mut Calls, number: u64) -> bool {
    cancel(c, &Owner::Entry(number))
}
pub(crate) fn cancel_resource(c: &mut Calls, resource: &crate::Resource) -> bool {
    cancel(c, &Owner::Resource(resource.clone()))
}
pub(crate) fn cancel_repository(c: &mut Calls, repository: Repository) -> bool {
    cancel(c, &Owner::Repository(repository))
}
fn cancel(c: &mut Calls, owner: &Owner) -> bool {
    let mut cancelled = false;
    for priority in [Priority::Fresh, Priority::Write, Priority::Keep, Priority::Slow] {
        let queue = match priority {
            Priority::Fresh => &mut c.fresh,
            Priority::Write => &mut c.write,
            Priority::Keep => &mut c.keep,
            Priority::Slow => &mut c.slow,
        };
        for _ in 0..queue.len() {
            let id = queue.pop().expect("bounded queue length measured");
            let call = c.slab.get_mut(id).expect("a queued call remains");
            if call.owner == *owner {
                match call.state {
                    State::Queued => call.state = State::Closed,
                    State::Out | State::Waiting | State::Closed | State::Joined => {
                        unreachable!("only queued calls sit in a class queue")
                    }
                }
                c.slab.retire(id);
                cancelled = true;
            } else {
                queue.push(id);
            }
        }
    }
    cancelled
}
pub(crate) fn send(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if !d.calls.is_ready() {
        return;
    }
    let Some(id) = next(&mut d.calls, &d.outbox, env) else {
        return;
    };
    let call = d.calls.slab.get_mut(id).expect("a queued call stays alive");
    match call.state {
        State::Queued => call.state = State::Out,
        State::Out | State::Waiting | State::Closed | State::Joined => unreachable!("a call is queued exactly once"),
    }
    call.joinable = true;
    let priority = call.priority;
    let owner = call.owner.clone();
    match owner {
        Owner::Entry(number) => crate::outbox::sent(d, env, number, out),
        Owner::Read(_) | Owner::Resource(_) | Owner::Repository(_) => {}
    }
    spend(d, env, priority);
    let call = d.calls.slab.get_mut(id).expect("the sent call remains");
    call.window = d.calls.budget.ends;
    let repository = call.repository;
    let op = call.op.clone();
    d.calls.sequence = d.calls.sequence.checked_add(1).expect("call sequence does not exhaust in a process");
    let token = Token::new(d.calls.sequence);
    let inserted = d.calls.flights.insert(token, id).expect("in-flight admission checked");
    assert!(inserted.is_none(), "call tokens are distinct, including retries");
    d.fact(Fact::Sent { priority });
    out.push(Request::Call { call: token, repository, op });
}
fn next(c: &mut Calls, outbox: &crate::outbox::Outbox, env: &Env<Limits>) -> Option<Id<Call>> {
    let waiting = !(crate::outbox::stop::active(outbox) || c.keep.is_empty() && c.slow.is_empty());
    let first = if env.now >= c.budget.ends { 0 } else { c.budget.first };
    let share = env.limits.rate.saturating_sub(env.limits.reserve);
    if !waiting || first < share {
        if let Some(id) = eligible(&mut c.fresh, &c.slab, outbox) {
            return Some(id);
        }
        if let Some(id) = eligible(&mut c.write, &c.slab, outbox) {
            return Some(id);
        }
    }
    if let Some(id) = eligible(&mut c.keep, &c.slab, outbox) {
        return Some(id);
    }
    eligible(&mut c.slow, &c.slab, outbox)
}
fn eligible(queue: &mut Queue<Id<Call>>, slab: &Slab<Call>, outbox: &crate::outbox::Outbox) -> Option<Id<Call>> {
    for _ in 0..queue.len() {
        let id = queue.pop().expect("counted queued call");
        let call = slab.get(id).expect("queued call remains");
        if crate::outbox::stop::call(outbox, &call.owner, &call.op) {
            return Some(id);
        }
        queue.push(id);
    }
    None
}
pub(crate) fn settling_ready(d: &Domain) -> bool {
    if !d.calls.is_ready() {
        return false;
    }
    for queue in [&d.calls.fresh, &d.calls.write, &d.calls.keep, &d.calls.slow] {
        for id in queue {
            let call = d.calls.slab.get(*id).expect("queued call remains");
            if crate::outbox::stop::call(&d.outbox, &call.owner, &call.op) {
                return true;
            }
        }
    }
    false
}
/// Apply the same reserved share before allocating a logical-call slot:
/// otherwise a sole slot can repeatedly be filled by foreground pumps before
/// a due background operation ever becomes visible to `next`.
pub(crate) fn background_owed(c: &Calls, env: &Env<Limits>) -> bool {
    let first = if env.now >= c.budget.ends { 0 } else { c.budget.first };
    env.limits.reserve > 0 && first >= env.limits.rate.saturating_sub(env.limits.reserve)
}
/// Start a window with the client's allowance and no forge cap.
fn roll(d: &mut Domain, env: &Env<Limits>) {
    let b = &mut d.calls.budget;
    b.left = env.limits.rate;
    b.ceiling = env.limits.rate;
    b.capped = None;
    b.ends = env.now.saturating_add(env.limits.window);
    b.first = 0;
    b.spent = false;
    d.alarms.cancel(Alarm::Window);
}
fn spend(d: &mut Domain, env: &Env<Limits>, priority: Priority) {
    if env.now >= d.calls.budget.ends {
        roll(d, env);
    }
    let b = &mut d.calls.budget;
    match priority {
        Priority::Fresh | Priority::Write => b.first = b.first.saturating_add(1),
        Priority::Keep | Priority::Slow => {}
    }
    let before = b.left;
    b.left = b.left.saturating_sub(1);
    if before > 0 && b.left == 0 {
        exhausted(d, env);
    }
}
fn settle(d: &mut Domain, env: &Env<Limits>, priority: Priority, window: Time, cost: u32) {
    let b = &mut d.calls.budget;
    if cost == 0 {
        if window == b.ends && env.now < b.ends {
            b.left = b.left.saturating_add(1).min(b.ceiling);
            match priority {
                Priority::Fresh | Priority::Write => b.first = b.first.saturating_sub(1),
                Priority::Keep | Priority::Slow => {}
            }
            if b.spent && b.left > 0 {
                b.spent = false;
                d.alarms.cancel(Alarm::Window);
            }
        }
        return;
    }
    let extra = cost.saturating_sub(1);
    if extra == 0 {
        return;
    }
    if env.now >= b.ends {
        roll(d, env);
    }
    let b = &mut d.calls.budget;
    match priority {
        Priority::Fresh | Priority::Write => b.first = b.first.saturating_add(extra),
        Priority::Keep | Priority::Slow => {}
    }
    let before = b.left;
    b.left = b.left.saturating_sub(extra);
    if before > 0 && b.left == 0 {
        exhausted(d, env);
    }
}
/// `left` has just reached 0 (forge/client.md, 6). A window the forge
/// capped is out when the forge's is; one it did not, when the
/// client's own ends.
fn exhausted(d: &mut Domain, env: &Env<Limits>) {
    if let Some(reset) = d.calls.budget.capped
        && reset > env.now
    {
        limited(d, env, reset);
        return;
    }
    d.calls.budget.spent = true;
    let until = d.calls.budget.ends;
    d.alarms.arm(Alarm::Window, until).expect("two budget alarms fit");
    d.fact(Fact::Spent { until });
}
/// Turn the forge's wall reset into the client's own time once, at the answer.
fn forge_reset(env: &Env<Limits>, reset_at: Wall) -> Option<Time> {
    let wait = Duration::from_nanos(reset_at.as_nanos().saturating_sub(env.wall.as_nanos()));
    if wait == Duration::ZERO { None } else { Some(env.now.saturating_add(wait.min(env.limits.window))) }
}
/// The forge's window (forge/client.md, 6): its `remaining` below what the
/// window has left becomes what it has left, and at 0 all four classes are
/// held until its reset.
fn forge_window(d: &mut Domain, env: &Env<Limits>, rate: api::Rate) {
    if env.now >= d.calls.budget.ends {
        roll(d, env);
    }
    if rate.remaining == 0 {
        if let Some(reset) = forge_reset(env, rate.reset_at) {
            limited(d, env, reset);
        }
        return;
    }
    let b = &mut d.calls.budget;
    if rate.remaining < b.ceiling {
        b.ceiling = rate.remaining;
        b.capped = forge_reset(env, rate.reset_at);
    }
    if rate.remaining < b.left {
        b.left = rate.remaining;
    }
}
pub(crate) fn window(d: &mut Domain, env: &Env<Limits>) {
    assert!(env.now >= d.calls.budget.ends, "window expires at its end");
    d.calls.budget.spent = false;
}
pub(crate) fn reset(d: &mut Domain, env: &Env<Limits>) {
    let at = d.calls.budget.reset.expect("reset is armed while refused");
    assert!(env.now >= at, "reset expires at its deadline");
    d.calls.budget.reset = None;
    let b = &mut d.calls.budget;
    if let Some(at) = b.capped
        && env.now >= at
    {
        b.capped = None;
        b.ceiling = env.limits.rate;
        if !b.spent {
            b.ends = env.now;
        }
    }
}
#[expect(clippy::too_many_arguments, reason = "the answer carries cost, free and rate beside its call and result")]
#[expect(clippy::too_many_lines, reason = "answers preserve the budget and route each call owner's terminal")]
pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    token: Token,
    cost: u32,
    free: u32,
    rate: Option<api::Rate>,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let id = d.calls.flights.remove(&token).expect("exactly one terminal per call token");
    let call = d.calls.slab.get_mut(id).expect("an in-flight call remains");
    match call.state {
        State::Out => call.state = State::Closed,
        State::Queued | State::Waiting | State::Closed | State::Joined => {
            unreachable!("terminal belongs to an outstanding call")
        }
    }
    let owner = call.owner.clone();
    let priority = call.priority;
    let window = call.window;
    let repository = call.repository;
    if let Op::Write(_) = call.op {
        invalidate_repository(&mut d.calls, repository);
    }
    settle(d, env, priority, window, cost.saturating_sub(free));
    if let Some(rate) = rate {
        forge_window(d, env, rate);
    }
    let result = match result {
        Ok(answer) => {
            let op = &d.calls.slab.get(id).expect("the terminal call remains").op;
            if let Err(excess) = bounds::answer(&answer, &env.limits) {
                match op {
                    Op::Read(_) => Err(Error::TooLarge(excess)),
                    Op::Write(_) => Err(Error::InvalidAnswer),
                }
            } else if !crate::api::accepts(op, &answer) {
                Err(Error::InvalidAnswer)
            } else {
                Ok(answer)
            }
        }
        Err(Error::Busy | Error::BaseMoved { .. }) => Err(Error::InvalidAnswer),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        d.fact(Fact::Failed { priority, error });
        match error {
            Error::RateLimited { after } => {
                limited(d, env, env.now.saturating_add(after));
                let retry = match &owner {
                    Owner::Read(_) | Owner::Entry(_) => true,
                    Owner::Resource(resource) => crate::keep::active_resource(&d.keep, resource),
                    Owner::Repository(repository) => crate::keep::active_repository(&d.keep, *repository),
                };
                let withdrawn = match owner {
                    Owner::Entry(number) => crate::outbox::withdrawn(d, number),
                    Owner::Read(_) | Owner::Resource(_) | Owner::Repository(_) => false,
                };
                let stopping_write = (crate::outbox::stop::active(&d.outbox) || withdrawn)
                    && match &d.calls.slab.get(id).expect("refused call remains").op {
                        Op::Write(_) => true,
                        Op::Read(_) => false,
                    };
                if retry && !stopping_write {
                    let call = d.calls.slab.get_mut(id).expect("the refused call remains");
                    call.state = State::Queued;
                    queued(&mut d.calls, id, priority);
                    return;
                }
            }
            Error::Unavailable | Error::Timeout => {
                if wait_read(d, env, id) {
                    return;
                }
            }
            Error::Forbidden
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
            | Error::Busy => {}
        }
    }
    d.calls.slab.retire(id);
    match owner {
        Owner::Read(owner) => finish_read(&mut d.calls, id, owner, result, out),
        Owner::Entry(number) => {
            let result = if crate::outbox::stop::active(&d.outbox) || crate::outbox::withdrawn(d, number) {
                match result {
                    Err(Error::RateLimited { .. }) => Err(Error::Timeout),
                    result => result,
                }
            } else {
                result
            };
            crate::outbox::answer::answered(d, env, number, result, out);
        }
        Owner::Resource(resource) => crate::keep::answer::answered_resource(d, env, &resource, token, result, out),
        Owner::Repository(repository) => crate::keep::answer::answered_repository(d, env, repository, result, out),
    }
}
fn finish_read(c: &mut Calls, id: Id<Call>, mut owner: Token, result: Result<Answer, Error>, out: &mut Queue<Request>) {
    while let Some(asker) = c.slab.get_mut(id).expect("terminal call remains until reclaim").askers.pop() {
        out.push(Request::Read { owner, result: result.clone() });
        let call = c.slab.get(asker).expect("joined asker remains");
        let Owner::Read(next) = call.owner else { unreachable!("only fresh askers join") };
        owner = next;
        c.slab.retire(asker);
    }
    out.push(Request::Read { owner, result });
}
fn wait_read(d: &mut Domain, env: &Env<Limits>, id: Id<Call>) -> bool {
    let call = d.calls.slab.get_mut(id).expect("failed call remains");
    match call.owner {
        Owner::Read(_) => {}
        Owner::Entry(_) | Owner::Resource(_) | Owner::Repository(_) => return false,
    }
    match call.op {
        Op::Read(_) => {}
        Op::Write(_) => return false,
    }
    call.failures = call.failures.saturating_add(1);
    if call.failures >= env.limits.read_attempts {
        return false;
    }
    let mut delay = env.limits.backoff;
    for _ in 1..call.failures {
        delay = delay.saturating_mul(2).min(env.limits.backoff_max);
        if delay == env.limits.backoff_max {
            break;
        }
    }
    let jitter = d.rng.below(delay.as_nanos());
    let delay = delay.saturating_add(Duration::from_nanos(jitter)).min(env.limits.backoff_max);
    call.state = State::Waiting;
    d.alarms.arm(Alarm::ReadRetry(id), env.now.saturating_add(delay)).expect("one retry alarm per call fits");
    true
}
pub(crate) fn retry(d: &mut Domain, id: Id<Call>) {
    let call = d.calls.slab.get_mut(id).expect("retry owns a pending call");
    match call.state {
        State::Waiting => call.state = State::Queued,
        State::Queued | State::Out | State::Closed | State::Joined => unreachable!("retry fires only while waiting"),
    }
    let priority = call.priority;
    queued(&mut d.calls, id, priority);
}
fn limited(d: &mut Domain, env: &Env<Limits>, reset: Time) {
    d.fact(Fact::Limited { reset });
    if reset <= env.now {
        return;
    }
    let until = match d.calls.budget.reset {
        Some(at) if at >= reset => at,
        Some(_) | None => reset,
    };
    d.calls.budget.reset = Some(until);
    d.alarms.arm(Alarm::Reset, until).expect("two budget alarms fit");
}
