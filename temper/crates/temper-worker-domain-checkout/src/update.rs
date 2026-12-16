//! One base update, from its admission through the hook and moves (temper/docs/design/domain/worker/bases.md, 3).

use alloc::boxed::Box;
use core::mem;

use skein_lib::bytes::copy_of;
use skein_lib::{Env, Id, List, Queue, Time, Token};

use crate::bases::{self, Operation, Placed, Step, Took, WarmHook, WarmSpec, Warmed};
use crate::cache::{Base, Borrowed, Cache, Claim, PACK_DUE};
use crate::domain::Domain;
use crate::git::{self, Done, Fault, Op};
use crate::hold::{self, Hold};
use crate::{Failure, Limits, PROGRAM_BYTES, Refusal, Request};

#[derive(Debug)]
pub(crate) struct Update {
    client: Token,
    spec: WarmSpec,
    store: Borrowed,
    from: Option<git::Commit>,
    pack_operations: u32,
    took: List<Took>,
    state: State,
}

/// The two halves of the exchange. Only the first uses a preparation permit.
#[derive(Clone, Copy, Debug)]
enum Phase {
    Before,
    After,
}

#[derive(Debug)]
enum State {
    Queued {
        since: Time,
    },
    Waiting,
    Running {
        phase: Phase,
        flight: Flight,
        aborted: bool,
    },
    Ready,
    /// Its move of the base, `Place` or, with an `end`, `Retire`, waits for the copies of the
    /// base in flight, until the deadline fixed when the wait began (domain/worker/bases.md, 4.1).
    Pending {
        phase: Phase,
        end: Option<End>,
        deadline: Time,
    },
    Placing {
        flight: Flight,
        when: u64,
    },
    Cleaning {
        phase: Phase,
        flight: Flight,
        end: End,
    },
    Closed,
}

#[derive(Debug)]
struct Flight {
    step: Step,
    asked: Time,
    deadline: Time,
}

#[derive(Debug)]
enum End {
    NoHook,
    Discarded,
    Differs { files: Box<[Box<[u8]>]>, cut: bool },
    Failed(Failed),
    Aborted,
}

impl End {
    /// Whether it sets the base aside: the update's move of it, which waits for copies.
    const fn retires(&self) -> bool {
        match self {
            End::NoHook | End::Failed(Failed { step: Step::Place, .. }) => true,
            End::Aborted | End::Discarded | End::Differs { .. } | End::Failed(_) => false,
        }
    }
}

#[derive(Debug)]
struct Failed {
    step: Step,
    failure: Failure,
    detail: Box<[u8]>,
}

impl Update {
    pub(crate) const fn queued_since(&self) -> Option<Time> {
        match self.state {
            State::Queued { since } => Some(since),
            State::Waiting
            | State::Running { .. }
            | State::Ready
            | State::Pending { .. }
            | State::Placing { .. }
            | State::Cleaning { .. }
            | State::Closed => None,
        }
    }

    pub(crate) const fn operation_deadline(&self) -> Option<Time> {
        match &self.state {
            State::Running { flight, .. } | State::Placing { flight, .. } | State::Cleaning { flight, .. } => {
                Some(flight.deadline)
            }
            State::Queued { .. } | State::Waiting | State::Ready | State::Pending { .. } | State::Closed => None,
        }
    }

    pub(crate) const fn is_preparing(&self) -> bool {
        match self.state {
            State::Waiting
            | State::Running { phase: Phase::Before, .. }
            | State::Pending { phase: Phase::Before, .. }
            | State::Cleaning { phase: Phase::Before, .. } => true,
            State::Queued { .. }
            | State::Running { phase: Phase::After, .. }
            | State::Pending { phase: Phase::After, .. }
            | State::Ready
            | State::Placing { .. }
            | State::Cleaning { phase: Phase::After, .. }
            | State::Closed => false,
        }
    }

    pub(crate) const fn is_ended(&self) -> bool {
        match self.state {
            State::Closed => true,
            State::Queued { .. }
            | State::Waiting
            | State::Running { .. }
            | State::Ready
            | State::Pending { .. }
            | State::Placing { .. }
            | State::Cleaning { .. } => false,
        }
    }

    fn take_took(&mut self) -> Box<[Took]> {
        mem::replace(&mut self.took, List::uncapped()).into_boxed()
    }

    fn end(&mut self, phase: Phase, end: End, out: &mut Queue<Request>) -> State {
        let client = self.client;
        let took = self.take_took();
        match phase {
            Phase::Before => {
                let warmed = match end {
                    End::NoHook => Warmed::NoHook { from: self.from, took },
                    End::Failed(Failed { step, failure, detail }) => Warmed::Failed { failure, step, detail, took },
                    End::Aborted => Warmed::Aborted { took },
                    End::Discarded | End::Differs { .. } => unreachable!("the hook has not run"),
                };
                out.push(Request::Warmed { client, warmed });
            }
            Phase::After => {
                let placed = match end {
                    End::Discarded => Placed::Discarded { took },
                    End::Differs { files, cut } => Placed::Differs { files, cut, took },
                    End::Failed(Failed { step, failure, detail }) => Placed::Failed { failure, step, detail, took },
                    End::Aborted => Placed::Aborted { took },
                    End::NoHook => unreachable!("the hook has run"),
                };
                out.push(Request::Placed { client, placed });
            }
        }
        State::Closed
    }

    fn store(&mut self, cache: &mut Cache, id: Id<Hold>, env: &Env<Limits>, out: &mut Queue<Request>) -> State {
        match cache.claim(self.store.store, id) {
            Claim::Made => self.look(cache, id, env, out),
            Claim::Waiting => State::Waiting,
            Claim::Make { aside } => {
                let op = Op::Store {
                    store: self.store.token,
                    aside,
                    remote: self.spec.remote.clone(),
                    identity: self.spec.identity,
                    account: self.spec.account,
                    git: self.spec.git.clone(),
                };
                let flight = ask(id, Step::Store, op, env, out);
                State::Running { phase: Phase::Before, flight, aborted: false }
            }
        }
    }

    fn look(&mut self, cache: &mut Cache, id: Id<Hold>, env: &Env<Limits>, out: &mut Queue<Request>) -> State {
        let spec = &self.spec;
        let op = Operation::Look {
            remote: spec.remote.clone(),
            head: spec.head,
            identity: spec.identity,
            account: spec.account,
        };
        self.run((Phase::Before, op), cache, id, env, out)
    }

    fn run(
        &mut self,
        (phase, op): (Phase, Operation),
        cache: &mut Cache,
        id: Id<Hold>,
        env: &Env<Limits>,
        out: &mut Queue<Request>,
    ) -> State {
        let step = match op {
            Operation::Look { .. } => {
                cache.count_fetch(self.store.store);
                Step::Look
            }
            Operation::Copy { .. } => Step::Copy,
            Operation::Make { .. } => Step::Make,
            Operation::CheckOut { .. } => {
                self.pack_operations = self.pack_operations.saturating_add(1);
                Step::CheckOut
            }
            Operation::Contents { .. } => {
                self.pack_operations = self.pack_operations.saturating_add(1);
                Step::Contents
            }
            Operation::Check { .. } => Step::Check,
            Operation::Pack { store } => {
                self.pack_operations = 0;
                if store {
                    cache.reset_fetches(self.store.store);
                }
                Step::Pack
            }
            Operation::Place { .. } | Operation::Discard | Operation::Retire => unreachable!("moves cannot be cut"),
        };
        let flight = ask(id, step, self.op(op), env, out);
        State::Running { phase, flight, aborted: false }
    }

    fn op(&self, operation: Operation) -> Op {
        let at = bases::Place { base: self.store.token, git: self.spec.git.clone() };
        Op::Base { at, operation: Box::new(operation) }
    }

    /// The `Place`, once no copy reads the base: it waits for the copies in flight
    /// (domain/worker/bases.md, 4.1).
    fn move_in(&self, cache: &mut Cache, id: Id<Hold>, env: &Env<Limits>, out: &mut Queue<Request>) -> State {
        let deadline = env.now.saturating_add(env.limits.local_timeout);
        if cache.want_move(self.store.store, id) {
            return State::Pending { phase: Phase::After, end: None, deadline };
        }
        self.place(id, deadline, env, out)
    }

    fn place(&self, id: Id<Hold>, deadline: Time, env: &Env<Limits>, out: &mut Queue<Request>) -> State {
        let when = env.wall.as_nanos();
        let op = self.op(Operation::Place { remote: self.spec.remote.clone(), head: self.spec.head, when });
        let flight = ask_until(id, Step::Place, op, deadline, env, out);
        State::Placing { flight, when }
    }

    /// Set aside what `end` leaves: a `Retire` of the base waits for the copies in flight as a
    /// `Place` does, a `Discard` of `warming` does not.
    fn clean(
        &self,
        cache: &mut Cache,
        (phase, end): (Phase, End),
        id: Id<Hold>,
        env: &Env<Limits>,
        out: &mut Queue<Request>,
    ) -> State {
        let deadline = env.now.saturating_add(env.limits.local_timeout);
        if end.retires() && cache.want_move(self.store.store, id) {
            return State::Pending { phase, end: Some(end), deadline };
        }
        self.clean_until(phase, end, id, deadline, env, out)
    }

    fn clean_until(
        &self,
        phase: Phase,
        end: End,
        id: Id<Hold>,
        deadline: Time,
        env: &Env<Limits>,
        out: &mut Queue<Request>,
    ) -> State {
        let (step, op) =
            if end.retires() { (Step::Retire, Operation::Retire) } else { (Step::Discard, Operation::Discard) };
        let flight = ask_until(id, step, self.op(op), deadline, env, out);
        State::Cleaning { phase, flight, end }
    }

    fn time(&mut self, flight: Flight, now: Time) {
        self.took.push(Took { step: flight.step, time: now.saturating_since(flight.asked) }).expect("step timings");
    }
}

fn ask(id: Id<Hold>, step: Step, op: Op, env: &Env<Limits>, out: &mut Queue<Request>) -> Flight {
    let deadline = env.now.saturating_add(hold::operation_timeout(&op, &env.limits));
    ask_until(id, step, op, deadline, env, out)
}

/// Ask `op` against a deadline fixed earlier, as a move that waited does.
fn ask_until(id: Id<Hold>, step: Step, op: Op, deadline: Time, env: &Env<Limits>, out: &mut Queue<Request>) -> Flight {
    out.push(Request::Io { owner: id.token(), op, deadline });
    Flight { step, asked: env.now, deadline }
}

pub(crate) fn warm(domain: &mut Domain, env: &Env<Limits>, client: Token, spec: WarmSpec, out: &mut Queue<Request>) {
    let store = if fits(&spec, &env.limits) { domain.cache.borrow_base(&spec.remote) } else { Err(Refusal::Invalid) };
    let store = match store {
        Ok(store) => store,
        Err(refusal) => {
            out.push(Request::Warmed { client, warmed: Warmed::Refused { refusal } });
            return;
        }
    };
    let (from, pack_operations) = match domain.cache.base(store.store) {
        Some(base) => (Some(base.head), base.pack_operations),
        None => (None, 0),
    };
    let update = Update {
        client,
        spec,
        store,
        from,
        pack_operations,
        took: List::uncapped(),
        state: State::Queued { since: env.now },
    };
    let id = domain.holds.insert(Hold::update(update)).expect("one hold per place, and room for retired holds");
    out.push(Request::Held { client, hold: id.token() });
    if domain.active < env.limits.preparations {
        admit(domain, env, id, out);
    } else {
        domain.queued.push(id);
    }
}

fn fits(spec: &WarmSpec, limits: &Limits) -> bool {
    let program = match &spec.git {
        Some(git) => {
            git.starts_with(b"/") && !git.contains(&0) && skein_lib::len_u64(git.len()) <= u64::from(PROGRAM_BYTES)
        }
        None => true,
    };
    hold::named(&spec.remote, limits) && !spec.remote.contains(&b'\n') && !spec.remote.contains(&0) && program
}

fn updating(holds: &mut skein_lib::Slab<Hold>, id: Id<Hold>) -> Option<&mut Update> {
    holds.get_mut(id)?.warming_mut()
}

pub(crate) fn admit(domain: &mut Domain, env: &Env<Limits>, id: Id<Hold>, out: &mut Queue<Request>) {
    let update = updating(&mut domain.holds, id).expect("an admitted update lives");
    domain.active = domain.active.checked_add(1).expect("one permit per admitted preparation");
    update.state = update.store(&mut domain.cache, id, env, out);
}

pub(crate) fn resume_store(domain: &mut Domain, env: &Env<Limits>, id: Id<Hold>, out: &mut Queue<Request>) {
    let update = updating(&mut domain.holds, id).expect("a waiting update lives");
    update.state = update.store(&mut domain.cache, id, env, out);
}

pub(crate) fn place(domain: &mut Domain, env: &Env<Limits>, hold: Token, hook: WarmHook, out: &mut Queue<Request>) {
    let id = Id::from_token(hold);
    let Some(update) = updating(&mut domain.holds, id) else { return };
    update.state = match update.state {
        State::Ready => match hook {
            WarmHook::Passed => {
                let op = Operation::Check { head: update.spec.head };
                update.run((Phase::After, op), &mut domain.cache, id, env, out)
            }
            WarmHook::Failed => update.clean(&mut domain.cache, (Phase::After, End::Discarded), id, env, out),
        },
        State::Queued { .. }
        | State::Waiting
        | State::Running { .. }
        | State::Pending { .. }
        | State::Placing { .. }
        | State::Cleaning { .. }
        | State::Closed => return,
    };
}

pub(crate) fn abort(domain: &mut Domain, env: &Env<Limits>, hold: Token, out: &mut Queue<Request>) {
    let id = Id::from_token(hold);
    let update = updating(&mut domain.holds, id).expect("an addressed update lives");
    let was_preparing = update.is_preparing();
    let mut copies = None;
    match &mut update.state {
        State::Queued { .. } => {
            crate::cache::unqueue(&mut domain.queued, id);
            update.state = update.end(Phase::Before, End::Aborted, out);
        }
        State::Waiting => {
            domain.cache.unwait(update.store.store, id);
            update.state = update.end(Phase::Before, End::Aborted, out);
        }
        State::Running { aborted, .. } => {
            if !*aborted {
                *aborted = true;
                out.push(Request::Cancel { owner: hold });
            }
        }
        // A waiting `Place` ends its update discarded, the base as it was; a `Retire` is committed to.
        State::Pending { end: None, .. } => {
            copies = Some(domain.cache.end_move(update.store.store));
            update.state = update.clean(&mut domain.cache, (Phase::After, End::Aborted), id, env, out);
        }
        State::Cleaning { end, .. } => match end {
            // Retirement already commits to removing the old base, or settles a failed Place.
            End::NoHook | End::Failed(Failed { step: Step::Place, .. }) | End::Aborted => return,
            End::Discarded | End::Differs { .. } | End::Failed(_) => {
                // Set aside staging before answering; the discard's move is not cut.
                *end = End::Aborted;
            }
        },
        // A waiting `Retire` is committed to, as a running move is.
        State::Pending { end: Some(_), .. } | State::Ready | State::Placing { .. } | State::Closed => return,
    }
    conclude(domain, env, id, was_preparing, out);
    if let Some(waiters) = copies {
        hold::resume_copies(domain, env, waiters, out);
    }
    hold::admissions(domain, env, out);
}

/// The last copy in flight of the base ended: an update's move that waited for it goes on,
/// or, with its deadline passed, is never asked (domain/worker/bases.md, 4.1).
pub(crate) fn copies_ended(domain: &mut Domain, env: &Env<Limits>, id: Id<Hold>, out: &mut Queue<Request>) {
    let Some(update) = updating(&mut domain.holds, id) else { return };
    let State::Pending { .. } = update.state else { return };
    let was_preparing = update.is_preparing();
    let State::Pending { phase, end, deadline } = mem::replace(&mut update.state, State::Closed) else {
        unreachable!("checked pending above")
    };
    let late = env.now >= deadline;
    let mut copies = None;
    update.state = match (end, late) {
        (None, false) => update.place(id, deadline, env, out),
        (None, true) => {
            copies = Some(domain.cache.end_move(update.store.store));
            update.clean(&mut domain.cache, (Phase::After, End::Discarded), id, env, out)
        }
        (Some(end), false) => update.clean_until(phase, end, id, deadline, env, out),
        (Some(end), true) => update.end(phase, end, out),
    };
    conclude(domain, env, id, was_preparing, out);
    if let Some(waiters) = copies {
        hold::resume_copies(domain, env, waiters, out);
    }
    hold::admissions(domain, env, out);
}

pub(crate) fn done(domain: &mut Domain, env: &Env<Limits>, owner: Token, done: Done, out: &mut Queue<Request>) {
    let id = Id::from_token(owner);
    let update = updating(&mut domain.holds, id).expect("an update lives until its git ends");
    let was_preparing = update.is_preparing();
    let mut store_waiters = None;
    update.state = match mem::replace(&mut update.state, State::Closed) {
        State::Running { phase, flight, aborted } => {
            let step = flight.step;
            update.time(flight, env.now);
            if step == Step::Store {
                let succeeded = done == Done::Succeeded;
                store_waiters = Some(domain.cache.finished(update.store.store, id, succeeded));
            }
            if aborted {
                update.clean(&mut domain.cache, (phase, End::Aborted), id, env, out)
            } else {
                update.completed((phase, step, done), &mut domain.cache, id, env, domain.copies, out)
            }
        }
        State::Placing { flight, when } => {
            update.time(flight, env.now);
            let head = update.spec.head;
            if done == Done::Succeeded {
                let base = Base { head, when, pack_operations: update.pack_operations };
                domain.cache.set_base(update.store.store, Some(base));
                let took = update.take_took();
                out.push(Request::Placed { client: update.client, placed: Placed::Warmed { head, took } });
                State::Closed
            } else {
                domain.cache.set_base(update.store.store, None);
                update.clean(&mut domain.cache, (Phase::After, End::Failed(failed(Step::Place, done))), id, env, out)
            }
        }
        State::Cleaning { phase, flight, end } => {
            let step = flight.step;
            update.time(flight, env.now);
            if step == Step::Retire {
                domain.cache.set_base(update.store.store, None);
            }
            let end = match end {
                End::Aborted | End::Failed(_) => end,
                End::Discarded | End::Differs { .. } | End::NoHook => {
                    if done == Done::Succeeded {
                        end
                    } else {
                        End::Failed(failed(step, done))
                    }
                }
            };
            update.end(phase, end, out)
        }
        State::Queued { .. } | State::Waiting | State::Ready | State::Pending { .. } | State::Closed => {
            unreachable!("no git in flight")
        }
    };
    conclude(domain, env, id, was_preparing, out);
    if let Some(settled) = store_waiters {
        hold::resume_store(domain, env, settled, out);
    }
    hold::admissions(domain, env, out);
}

impl Update {
    fn completed(
        &mut self,
        (phase, step, done): (Phase, Step, Done),
        cache: &mut Cache,
        id: Id<Hold>,
        env: &Env<Limits>,
        copies: bases::Copies,
        out: &mut Queue<Request>,
    ) -> State {
        let head = self.spec.head;
        let identity = self.spec.identity;
        let account = self.spec.account;
        let next = match step {
            Step::Store if done == Done::Succeeded => return self.look(cache, id, env, out),
            Step::Look if let Done::Base(bases::Done::Looked { hook }) = done => {
                if !hook {
                    return self.clean(cache, (phase, End::NoHook), id, env, out);
                }
                match self.from {
                    Some(_) => Operation::Copy { by: copies },
                    None => Operation::Make { remote: self.spec.remote.clone() },
                }
            }
            Step::Make | Step::Copy if done == Done::Succeeded => Operation::CheckOut { head, identity, account },
            Step::CheckOut if done == Done::Succeeded => Operation::Contents { head, identity, account },
            Step::Contents if done == Done::Succeeded => {
                let took = self.take_took();
                let warmed = Warmed::Ready { base: self.store.token, from: self.from, took };
                out.push(Request::Warmed { client: self.client, warmed });
                return State::Ready;
            }
            Step::Check if let Done::Base(bases::Done::Checked { files, cut }) = done => {
                if !files.is_empty() && !hold::paths_fit(&files, &env.limits) {
                    let failed = failed(Step::Check, Done::Failed { fault: Fault::Broken });
                    return self.clean(cache, (phase, End::Failed(failed)), id, env, out);
                }
                if !files.is_empty() || cut {
                    return self.clean(cache, (phase, End::Differs { files, cut }), id, env, out);
                }
                let store = cache.store_due(self.store.store);
                if self.pack_operations < PACK_DUE && !store {
                    return self.move_in(cache, id, env, out);
                }
                Operation::Pack { store }
            }
            Step::Pack => return self.move_in(cache, id, env, out),
            Step::Store | Step::Look | Step::Make | Step::Copy | Step::CheckOut | Step::Contents | Step::Check => {
                return self.clean(cache, (phase, End::Failed(failed(step, done))), id, env, out);
            }
            Step::Place | Step::Discard | Step::Retire => unreachable!("moves settle in their own states"),
        };
        self.run((phase, next), cache, id, env, out)
    }
}

fn conclude(domain: &mut Domain, env: &Env<Limits>, id: Id<Hold>, was_preparing: bool, out: &mut Queue<Request>) {
    let update = updating(&mut domain.holds, id).expect("an update lives until it ends");
    if was_preparing && !update.is_preparing() {
        domain.active = domain.active.checked_sub(1).expect("a settled update returns its permit once");
    }
    if update.is_ended() {
        let waiters = domain.cache.end_update(update.store.store);
        domain.holds.retire(id);
        hold::resume_copies(domain, env, waiters, out);
    }
}

fn failed(step: Step, done: Done) -> Failed {
    let (fault, detail) = match done {
        Done::Failed { fault } => (fault, copy_of(fault.name())),
        Done::FailedWithOutput { fault, diagnostic } => {
            let words = diagnostic.output();
            (fault, copy_of(if words.is_empty() { fault.name() } else { words }))
        }
        Done::Base(_)
        | Done::ChatFiles(_)
        | Done::DocumentFiles { .. }
        | Done::InvalidDocuments(_)
        | Done::ParentUnreachable { .. }
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::CommitMessages { .. }
        | Done::Brings { .. }
        | Done::Merged
        | Done::Conflicted { .. }
        | Done::Succeeded
        | Done::Fetched { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected => (Fault::Broken, copy_of(b"unexpected git answer")),
    };
    Failed { step, failure: hold::failure(0, fault), detail }
}
