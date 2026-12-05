//! The run child domain's state and its entry points (smith/docs/design/domain/run-start.md, section 1, and smith/docs/design/domain/run.md, section 5, and smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run.md, section 9
//! ; skein/docs/foundation/programming-model.md, sections 4.5 and 6.3). [`Domain`]
//! retains seeded admission randomness, runs, conversations, delegated calls,
//! alarms, deferred wind-down effects and uncapped facts.
//! [`step`] accepts parent events, [`fire`] handles due alarms and [`resume`]
//! emits deferred child closures and main's yield after a reclaim point. All three emit
//! requests into uncapped queues. Facts are kept losslessly and drained by count.
//! This module never knows provider syntax, credential
//! secrets, host policy or the contents of a delivered receipt.

use skein_lib::{Deadlines, Env, Queue, Rng, Slab, Time, Token};

use crate::boundary::{Event, Request};
use crate::call::Calls;
use crate::facts::{self, Fact, Facts};
use crate::limits::Limits;
use crate::run::{self, Alarm, Conversation, Run};

/// The run child domain's state.
#[derive(Debug)]
pub struct Domain {
    pub(crate) rg_available: bool,
    pub(crate) host_reach: bool,
    pub(crate) rng: Rng,
    pub(crate) runs: Slab<Run>,
    pub(crate) conversations: Slab<Conversation>,
    /// Calls of conversations to the run.
    pub(crate) calls: Calls,
    pub(crate) alarms: Deadlines<Alarm>,
    pub(crate) facts: Facts,
    pub(crate) ready: crate::wind_down::Ready,
}

impl Domain {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_runs(&self) -> &Slab<Run> {
        &self.runs
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_calls(&self) -> &Slab<crate::call::Call> {
        self.calls.inspection_slab()
    }

    /// A domain with room for `limits` and the machine’s startup `rg` availability, drawing absent identities from `seed`.
    #[must_use]
    pub fn new(limits: &Limits, rg_available: bool, seed: u64) -> Domain {
        Domain {
            rg_available,
            host_reach: false,
            rng: Rng::new(seed),
            runs: Slab::with_capacity(limits.runs),
            conversations: Slab::with_capacity(limits.conversations),
            calls: Calls::with_capacity(limits.calls),
            alarms: Deadlines::with_capacity(crate::limits::alarms(limits).expect("valid limits")),
            facts: Facts::new(),
            ready: crate::wind_down::Ready::with_capacity(limits.runs),
        }
    }

    /// Set the startup confinement fact for the runs started by this domain.
    #[must_use]
    pub fn with_host_reach(mut self, host_reach: bool) -> Self {
        self.host_reach = host_reach;
        self
    }

    /// Child closures that may go on after a reclaim point.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.ready.is_ready()
    }

    /// Runs present, closed ones included until they are reclaimed.
    #[must_use]
    pub fn runs(&self) -> u32 {
        self.runs.len()
    }

    /// Conversations present, ended ones included until they are reclaimed.
    #[must_use]
    pub fn conversations(&self) -> u32 {
        self.conversations.len()
    }

    /// When the earliest alarm falls due.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.alarms.next()
    }

    /// Whether an alarm is due at `now`. While one is, the loop fires the
    /// root domain, which calls [`fire`].
    #[must_use]
    pub fn is_due(&self, now: Time) -> bool {
        match self.alarms.next() {
            Some(at) => at <= now,
            None => false,
        }
    }

    /// Calls of conversations to the run, returned ones included until they
    /// are reclaimed.
    #[must_use]
    pub fn calls(&self) -> u32 {
        self.calls.len()
    }

    /// The oldest observation, retaining the time of the entrance that made it.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }

    /// The observations queued for the parent.
    #[must_use]
    pub fn pending_facts(&self) -> u32 {
        self.facts.len()
    }

    /// The reclaim point: frees what closed in this iteration.
    pub fn reclaim(&mut self) {
        self.runs.reclaim();
        self.conversations.reclaim();
        self.calls.reclaim();
        self.ready.promote();
    }
}

/// Handles one event, emitting requests into an uncapped queue.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    domain.facts.begin(env.now);
    let mark = out.len();
    take(domain, env, event, out);
    facts::tell(&mut domain.facts, &domain.runs, &domain.conversations, out, mark);
}

fn take(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::HostReturned { relay, reply } => run::host_returned(domain, env, relay, reply, out),
        Event::Start {
            reply_to,
            host_run,
            activation,
            identity,
            window,
            messages,
            charter,
            workspace,
            transcript,
            resumed,
            tell_parts,
        } => {
            run::start(
                domain,
                env,
                run::Start {
                    reply_to,
                    host_run,
                    activation,
                    identity,
                    window,
                    messages,
                    charter,
                    workspace,
                    transcript,
                    resumed,
                    tell_parts,
                },
                out,
            );
        }
        Event::Acknowledge { run, turn } => run::acknowledge(domain, run, turn),
        Event::Message { finish_requested, run, name, label, text } => {
            run::message(domain, env, run, crate::Message { finish_requested, name, label, text }, out);
        }
        Event::Turn { conversation, record, sequence, opens_window } => {
            run::turn(domain, conversation, record, sequence, opens_window, out);
        }
        Event::Cancel { run } => run::cancel_now(domain, run, out),
        Event::Drain { run, grace } => run::drain(domain, run, grace, env.now, out),
        Event::PartKept { run, number } => run::part_kept(domain, run, number),
        Event::Started { conversation, peer } => run::started(domain, conversation, peer, out),
        Event::JobsCancelled { conversation } => run::jobs_cancelled(domain, env, conversation, out),
        Event::Yielded { conversation, stop, text, held } => {
            run::yielded(domain, env, conversation, stop, &text, held, out);
        }
        Event::Priced { conversation, own_spent, subtree_spent } => {
            run::priced(domain, conversation, own_spent, subtree_spent, out);
        }
        Event::Used { conversation, spend } => run::used(domain, conversation, spend, out),
        Event::Ended { conversation, end, spend, detail } => run::ended(domain, conversation, end, spend, detail, out),
        Event::Read { owner, read } => run::read(domain, env, owner, read, out),
        Event::HooksProbed { owner, hooks } => run::hooks_probed(domain, env, owner, hooks, out),
        Event::Delegated { conversation, call, name, ask, deadline, held } => {
            run::delegated(domain, env, conversation, call, name, ask, deadline, held, out);
        }
        Event::Withdraw { conversation, call } => run::withdraw(domain, conversation, call, out),
        Event::Checked { owner, ran } => run::checked(domain, env, owner, ran, out),
        Event::Aborted { owner } => run::aborted(domain, owner, out),
        Event::Delivered { owner, delivery } => run::delivered(domain, owner, delivery, out),
    }
}

/// Fires the earliest alarm due at `env.now` into an uncapped request queue.
/// A stage fires its alarms after its input events, so
/// progress that arrived in the same iteration wins over a deadline that passed
/// while the loop waited.
pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(alarm) = domain.alarms.expire(env.now) else {
        return;
    };
    domain.facts.begin(env.now);
    let mark = out.len();
    match alarm {
        Alarm::Deadline { run } => run::deadline(domain, run, out),
        Alarm::Park { run } => run::park(domain, run, out),
        Alarm::Grace { run } => run::cut(domain, run, out),
        Alarm::Call { call } => run::expired(domain, call, out),
        Alarm::Host { call } => run::host_alarm(domain, env, call, out),
    }
    facts::tell(&mut domain.facts, &domain.runs, &domain.conversations, out, mark);
}

/// Emits one deferred wind-down effect from the generation promoted at reclaim.
pub fn resume(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.facts.begin(env.now);
    let mark = out.len();
    run::resume(domain, out);
    facts::tell(&mut domain.facts, &domain.runs, &domain.conversations, out, mark);
}

pub use run::{close_drained, completion_overflow, completion_permit, cutting, part, reserve, settle_reservation};

/// Arm the drain's grace after a provider terminal has released its reservation.
pub fn completion_settled(domain: &mut Domain, conversation: Token, now: Time) {
    if let Some(id) = owner(domain, conversation) {
        run::arm_grace(domain, skein_lib::Id::from_token(id), now);
    }
}

/// Live run that owns this conversation, for its parent's acknowledgement routing.
#[must_use]
pub fn owner(domain: &Domain, conversation: Token) -> Option<Token> {
    let conversation = domain.conversations.get(skein_lib::Id::from_token(conversation))?;
    Some(conversation.run.token())
}

/// The charter of the live run that owns this conversation.
#[must_use]
pub fn conversation_charter(domain: &Domain, conversation: Token) -> Option<&crate::Charter> {
    let conversation = domain.conversations.get(skein_lib::Id::from_token(conversation))?;
    Some(&domain.runs.get(conversation.run)?.charter)
}

/// The host's logical name for the run owning a live conversation.
#[must_use]
pub fn host_name(domain: &Domain, conversation: Token) -> Option<Token> {
    let conversation = domain.conversations.get(skein_lib::Id::from_token(conversation))?;
    Some(domain.runs.get(conversation.run)?.host_name)
}
