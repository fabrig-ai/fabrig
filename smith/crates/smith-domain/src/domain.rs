//! The domain's state and its entry points (skein/docs/foundation/programming-model.md, sections 4.5 and 6.3). Each hands what it is
//! given to the child domain it is for, then completes the hand-offs between
//! the child domains (skein/docs/foundation/programming-model.md, section 4.5) before it returns, routing what is for the protocol
//! layer out.
//! It retains the run and session children, conversation and credential
//! bindings and issued renewal policies, pending starts, turn handoffs, unsent completions waiting for
//! acknowledgements or renewable grants, uncapped handoff queues, notices and facts awaiting the owner. [`step`],
//! [`fire`] and [`resume`] are its entries (smith/docs/design/domain/run.md, section 2, smith/docs/design/domain/run-start.md, section 1, smith/docs/design/domain/run.md, sections 9, 12
//! ; smith/docs/design/domain/session.md, sections 3–5). It never knows provider
//! wire syntax, encoded turn size, credential secrets, forge state or host delivery policy.
//! Facts are kept losslessly in uncapped queues and drained by their queued count.
//!
//! Hand-offs between the run and the sessions go both ways, so a chain of them
//! could go on within one step: a session's delegated call that the run
//! answers at once, an answer that lets the session start its next batch, a
//! close that withdraws a call whose sub-agent the run closes in turn. Two of
//! the run's records therefore reach a session only from the ready list
//! (skein/docs/foundation/programming-model.md, section 2): a `Return`, which the peer's delegated
//! call holds as its answer, and a `Close`, which the peer holds. The loop
//! drains the list with [`resume`] at the start of the domain's stage in a
//! later iteration, after the reclaim point, so a session starts at most one
//! batch of delegated calls an iteration, and a close cascades down the
//! sub-agent tree one level an iteration. A session takes either in any state
//! it can be in when it comes (it waits for each delegated call's answer, and
//! takes a close in any state, dropping it once it has ended). The run's `Open`
//! and `Say` go at once: they emit no delegated call or yield. Their unsent
//! completion may be denied by the root gate, adding one synchronous session
//! terminal and its run notice. `Return` and `Close` remain deferred, so this
//! cannot recurse through ancestors. A `Say` must reach the session while it
//! is still yielded, before its time can run out.
//!
//! An entry point's initial hand-offs have a finite bounded unsent settlement
//! pair in addition to the child domain it is
//! for (a session's step, say), the run's steps for what that emitted, the
//! sessions' steps for what the run opened or said at once, and the run's for
//! what those emitted. Requests go through uncapped queues along that chain.

use alloc::boxed::Box;
use skein_lib::{Deadlines, Env, Id, Map, Queue, ReplyTo, Rng, Set, Slab, Time, Token};
use smith_domain_run as run;
use smith_domain_session::{self as session};

use crate::boundary::{Event, GrantName, Request};
use crate::config::Config;
use crate::facts::Fact;
use crate::limits::{self, Limits};
use crate::peer::Peer;
use crate::route;

/// The agent domain's state: its child domains', what it keeps of each
/// conversation between them, and facts awaiting the owner's drain.
#[derive(Debug)]
pub struct Domain {
    pub(crate) config: Config,
    pub(crate) run: run::Domain,
    pub(crate) session: session::Domain,
    /// The conversations the run opened, until their sessions end.
    pub(crate) peers: Slab<Peer>,
    pub(crate) starts: Slab<StartContext>,
    pub(crate) turns: Slab<TurnHandoff>,
    /// Peers by the run's token for their conversation, which is their
    /// session's opener, and by their session's own.
    pub(crate) conversations: Map<Token, Id<Peer>>,
    pub(crate) sessions: Map<Token, Id<Peer>>,
    /// Delegated calls between a session's `Delegate` and its answer, by the
    /// session's token for them.
    pub(crate) flights: Map<Token, Flight>,
    pub(crate) grants: Map<u32, Credential>,
    pub(crate) renewals_held: bool,
    /// Unsent completions awaiting their account's next grant.
    pub(crate) grant_waits: Map<Token, route::PendingCompletion>,
    pub(crate) completions: Map<Token, IssuedCompletion>,
    /// One unsent main completion per run awaiting acknowledgement credit.
    pub(crate) pending: Map<Token, route::PendingCompletion>,
    pub(crate) notices: Queue<Request>,
    /// Issued command IO tokens retain their logical run until the terminal.
    pub(crate) commands: Map<Token, crate::operation::Command>,
    /// A yielded main job's process owner, until it exits or its activation ends.
    pub(crate) background_jobs: Map<Token, (Id<StartContext>, u32)>,
    pub(crate) background_alarms: Deadlines<Id<StartContext>>,
    pub(crate) ready: Ready,
    /// Tickets the peers hold.
    pub(crate) tickets: u32,
    /// What each child domain emits in a step, until it is routed. Empty
    /// between steps.
    pub(crate) run_out: Queue<run::Request>,
    pub(crate) session_out: Queue<session::Request>,
    facts: Queue<Fact>,
    pub(crate) content: Queue<crate::Content>,
    pub(crate) content_lost: u64,
}

/// Original parent right and optional history survive run admission/preparation.
/// The main takes history once; the terminal alone consumes the right.
#[derive(Debug)]
pub(crate) struct StartContext {
    /// Accounts authorized at this start, including any offered dynamically.
    pub(crate) model_accounts: Box<[u32]>,
    pub(crate) host_run: Token,
    pub(crate) run: Option<Token>,
    pub(crate) flow: crate::flow::Flow,
    pub(crate) background: crate::background::Background,
    pub(crate) reply_to: Option<ReplyTo>,
    pub(crate) transcript: Option<session::record::Transcript>,
    pub(crate) answered: Box<[u8]>,
    pub(crate) parts: Option<crate::resuming::Parts>,
    pub(crate) refused: Option<run::TranscriptRefusal>,
}

/// Single-use ownership while a main turn crosses the sibling seam.
/// Its consumed slot remains retired until the iteration's reclaim.
#[derive(Debug)]
pub(crate) struct TurnHandoff {
    pub(crate) turn: Option<session::record::Turn>,
    pub(crate) display: Option<session::record::TurnDisplay>,
}

/// Issued provider identity survives session closing and is consumed by its terminal.
#[derive(Debug)]
pub struct IssuedCompletion {
    pub(crate) renewable: bool,
    pub(crate) grant: Option<GrantName>,
    pub(crate) name: crate::llm::CompletionName,
}

#[derive(Debug)]
pub(crate) struct Credential {
    pub(crate) renewable: bool,
    pub(crate) name: GrantName,
    pub(crate) expires: Time,
    pub(crate) rejected: Option<u64>,
}

/// A delegated call in flight: the run serves it, and the peer's session
/// waits for its answer.
#[derive(Debug)]
pub struct Flight {
    pub(crate) peer: Id<Peer>,
    /// The session withdrew it.
    pub(crate) withdrawn: bool,
    /// Host calls, saves and children have no result when cut.
    pub(crate) omit_on_cut: bool,
    pub(crate) answer: Due,
}

impl Flight {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_answered(&self) -> bool {
        match self.answer {
            Due::Waiting { .. } => false,
            Due::Answered { .. } | Due::Yielding { .. } | Due::Withheld | Due::Cancelled { .. } => true,
        }
    }
}

/// What a delegated call's session is answered.
#[derive(Debug)]
pub(crate) enum Due {
    /// The run has not returned the call. Its reserved result slot may hold a finish's reply if accepted.
    Waiting { finish: Option<crate::Feedback> },
    /// The run's answer, kept under a ticket, waiting on the ready list.
    Answered { feedback: crate::Feedback, spent: u64 },
    /// The settled result yields so the run can append queued work before the next request.
    Yielding { feedback: crate::Feedback, spent: u64 },
    /// A parked own wait ends its live call while leaving the historical result withheld.
    Withheld,
    /// The run returned it cancelled, after the session withdrew it.
    Cancelled { spent: u64 },
}

/// A hand-off from the run to a session, held by what it is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Handoff {
    /// The run closed the peer's conversation.
    Close { peer: Id<Peer> },
    /// The run answered the delegated call the session names `owner`.
    Answer { owner: Token },
}

/// The hand-offs waiting for a later iteration, each at most once: those made
/// before the last reclaim point, which [`resume`] delivers, and those made
/// since, which wait for the next.
#[derive(Debug)]
pub(crate) struct Ready {
    now: Set<Handoff>,
    next: Set<Handoff>,
}

impl Ready {
    const fn with_capacity(capacity: u32) -> Ready {
        Ready { now: Set::with_capacity(capacity), next: Set::with_capacity(capacity) }
    }

    fn is_ready(&self) -> bool {
        !self.now.is_empty()
    }

    fn pop(&mut self) -> Option<Handoff> {
        let handoff = *self.now.first()?;
        self.now.remove(&handoff);
        Some(handoff)
    }

    /// Holds `handoff` until the next iteration.
    pub(crate) fn defer(&mut self, handoff: Handoff) {
        if !self.now.contains(&handoff) {
            self.next.insert(handoff).expect("room on the ready list for every hand-off");
        }
    }

    /// Forgets `handoff`, which is moot.
    pub(crate) fn forget(&mut self, handoff: Handoff) {
        self.now.remove(&handoff);
        self.next.remove(&handoff);
    }

    /// The reclaim point: what was deferred in this iteration may be delivered
    /// in the next.
    fn promote(&mut self) {
        for _ in 0..self.next.capacity() {
            let Some(handoff) = self.next.first().copied() else {
                break;
            };
            self.next.remove(&handoff);
            self.now.insert(handoff).expect("room on the ready list for every hand-off");
        }
    }
}

impl Domain {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_run(&self) -> &run::Domain {
        &self.run
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_session(&self) -> &session::Domain {
        &self.session
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_completions(&self) -> &Map<Token, IssuedCompletion> {
        &self.completions
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_flights(&self) -> &Map<Token, Flight> {
        &self.flights
    }

    /// Install the startup confinement fact before the domain handles a run.
    #[must_use]
    pub fn with_host_reach(mut self, host_reach: bool) -> Self {
        self.run = self.run.with_host_reach(host_reach);
        self
    }

    /// A domain with room for `limits`, which [`crate::valid`] accepts,
    /// drawing randomness from `seed`: each child domain's seed is drawn from
    /// it. `rg_available` records the machine’s startup lookup.
    #[must_use]
    pub fn new(limits: &Limits, config: Config, rg_available: bool, seed: u64) -> Domain {
        assert!(config.valid(limits), "configured endpoints and models fit their limits and are unique");
        let mut rng = Rng::new(seed);
        let session_seed = rng.next_u64();
        let run_seed = rng.next_u64();
        let peers = limits.run.conversations;
        let flights = limits::flights(limits).expect("valid limits");
        let handoffs = limits::handoffs(limits).expect("valid limits");
        Domain {
            config,
            run: run::Domain::new(&limits.run, rg_available, run_seed),
            session: session::Domain::new(&limits.session, session_seed),
            peers: Slab::with_capacity(peers),
            starts: Slab::with_capacity(limits.run.runs),
            // The turn-handoff slab grows on demand; retired slots wait for the
            // iteration's reclaim. u32::MAX is its uncapped form, with no output formula.
            turns: Slab::with_capacity(u32::MAX),
            conversations: Map::with_capacity(peers),
            sessions: Map::with_capacity(peers),
            flights: Map::with_capacity(flights),
            grants: Map::with_capacity(limits.accounts),
            completions: Map::with_capacity(limits.run.conversations),
            pending: Map::with_capacity(limits.run.conversations),
            renewals_held: false,
            grant_waits: Map::with_capacity(limits.run.conversations),
            notices: Queue::uncapped(),
            background_jobs: Map::uncapped(),
            background_alarms: Deadlines::with_capacity(limits.run.runs),
            commands: Map::with_capacity(limits::commands(limits).expect("valid limits")),
            ready: Ready::with_capacity(handoffs),
            tickets: 0,
            run_out: Queue::uncapped(),
            session_out: Queue::uncapped(),
            facts: Queue::uncapped(),
            content: Queue::with_capacity(limits.content_edge_records),
            content_lost: 0,
        }
    }

    /// The run child domain, for a world to look at.
    #[must_use]
    pub const fn run(&self) -> &run::Domain {
        &self.run
    }

    /// The session child domain, for a world to look at.
    #[must_use]
    pub const fn session(&self) -> &session::Domain {
        &self.session
    }

    /// Conversations the run opened whose sessions have not ended, ended ones
    /// included until they are reclaimed.
    #[must_use]
    pub const fn peers(&self) -> u32 {
        self.peers.len()
    }

    /// Delegated calls whose sessions have not been answered.
    #[must_use]
    pub fn flights(&self) -> u32 {
        self.flights.len()
    }

    /// Tickets held for the sessions: the asks of calls not dispatched yet,
    /// and the run's answers.
    #[must_use]
    pub const fn tickets(&self) -> u32 {
        self.tickets
    }

    /// Whether a pending record or completion needs durable host credit.
    #[must_use]
    pub fn waits_for_host_credit(&self) -> bool {
        for (_, context) in &self.starts {
            if context.flow.waits_for_host() {
                return true;
            }
        }
        for (owner, _) in &self.pending {
            let id = *self.sessions.get(owner).expect("held session");
            let conversation = self.peers.get(id).expect("held peer").conversation;
            if run::completion_waits_for_host(&self.run, conversation) {
                return true;
            }
        }
        false
    }

    /// When the earliest alarm falls due.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let child = skein_lib::earliest(self.session.next_deadline(), self.run.next_deadline());
        skein_lib::earliest(child, self.background_alarms.next())
    }

    /// Whether an alarm is due at `now`. The loop calls [`fire`] while one is.
    #[must_use]
    pub fn is_due(&self, now: Time) -> bool {
        match self.next_deadline() {
            Some(deadline) => deadline <= now,
            None => false,
        }
    }

    /// Whether something waits to go on: a session after a batch its tools
    /// answered at once, or a hand-off from the run. While one does, the loop
    /// calls [`resume`] at the start of the domain's stage, before its input
    /// events.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.run.is_ready() || self.session.is_ready() || self.ready.is_ready()
    }

    /// The oldest fact not drained yet, the run's or the sessions' (which the
    /// tools' are among).
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }

    /// Whether an emitted observation still waits for the parent's drain.
    #[must_use]
    pub fn has_facts(&self) -> bool {
        !self.facts.is_empty()
    }

    /// Facts held for the owner to drain, counted in its backlog
    /// (skein/docs/foundation/programming-model.md, 7.1).
    #[must_use]
    pub fn backlog(&self) -> u32 {
        self.facts.len()
    }

    /// Channel facts with content; capture policy remains the engine's.
    pub fn pop_content(&mut self) -> Option<crate::Content> {
        self.content.pop()
    }

    /// Content records queued for the owner to drain.
    #[must_use]
    pub fn pending_content(&self) -> u32 {
        self.content.len()
    }

    /// Optional content observations omitted by the current capture buffer.
    #[must_use]
    pub fn content_lost(&self) -> u64 {
        self.content_lost
    }

    /// The reclaim point: frees what closed in this iteration.
    pub fn reclaim(&mut self) {
        self.run.reclaim();
        self.session.reclaim();
        self.peers.reclaim();
        self.starts.reclaim();
        self.turns.reclaim();
        self.ready.promote();
    }
}

/// Handles one event, emitting requests into an uncapped queue.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    route::event(domain, env, event);
    settle(domain, env, out);
}

/// Fires the earliest due alarm (background, run, then session on a tie).
/// The loop fires after inputs, so already received progress wins a tie.
pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let run = domain.run.next_deadline();
    let session = domain.session.next_deadline();
    if let Some(background) = domain.background_alarms.next()
        && background <= env.now
        && skein_lib::earliest(Some(background), skein_lib::earliest(run, session)) == Some(background)
    {
        crate::background::fire(domain, env.now, out);
    } else if domain.run.is_due(env.now) && (!domain.session.is_due(env.now) || run <= session) {
        run::fire(&mut domain.run, &route::run_env(env), &mut domain.run_out);
    } else if domain.session.is_due(env.now) {
        session::fire(&mut domain.session, &route::session_env(env), &mut domain.session_out);
    }
    child_facts_gathered_before_handoff(domain);
    settle(domain, env, out);
}

/// Goes on with one thing that waits, emitting into an uncapped queue: a session
/// after a batch its tools answered within the step that started it, or a
/// hand-off from the run deferred in an earlier iteration.
pub fn resume(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if domain.run.is_ready() {
        run::resume(&mut domain.run, &route::run_env(env), &mut domain.run_out);
        child_facts_gathered_before_handoff(domain);
    } else if domain.session.is_ready() {
        session::resume(&mut domain.session, &route::session_env(env), &mut domain.session_out);
        child_facts_gathered_before_handoff(domain);
    } else if let Some(handoff) = domain.ready.pop() {
        route::deliver(domain, env, handoff);
    }
    settle(domain, env, out);
}

/// Completes the hand-offs, then gathers the facts.
fn settle(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    route::hand_off(domain, env, out);
    child_facts_gathered_before_handoff(domain);
}

/// Moves each child's facts before dispatch can consume their queued Open.
/// Popping facts produces no child work, so one pass over each child's count
/// at entry empties its queue.
pub(crate) fn child_facts_gathered_before_handoff(domain: &mut Domain) {
    for _ in 0..domain.run.pending_facts() {
        let fact = domain.run.pop_fact().expect("counted run fact");
        let opening = opening(domain, &fact);
        keep(domain, Fact::Run { fact, opening });
    }
    for _ in 0..domain.session.pending_facts() {
        let fact = domain.session.pop_fact().expect("counted session fact");
        keep(domain, Fact::Session { fact });
    }
}

fn keep(domain: &mut Domain, fact: Fact) {
    domain.facts.push(fact);
}

/// Gathering precedes hand-off: Open is still owned by the child's output queue.
fn opening(domain: &Domain, fact: &run::facts::Fact) -> Option<crate::Opening> {
    let conversation = match fact.kind {
        run::facts::FactKind::Opened { conversation, .. } => conversation,
        run::facts::FactKind::MessageRead { .. }
        | run::facts::FactKind::MessageFence { .. }
        | run::facts::FactKind::MessageUnread { .. }
        | run::facts::FactKind::MessageReceived { .. }
        | run::facts::FactKind::MessageRefused { .. }
        | run::facts::FactKind::Admitted { .. }
        | run::facts::FactKind::Prepared { .. }
        | run::facts::FactKind::Budget { .. }
        | run::facts::FactKind::Ended { .. }
        | run::facts::FactKind::Called { .. }
        | run::facts::FactKind::Returned { .. }
        | run::facts::FactKind::CheckStarted { .. }
        | run::facts::FactKind::CheckFinished { .. }
        | run::facts::FactKind::Delivered { .. }
        | run::facts::FactKind::Answered { .. } => return None,
    };
    for request in &domain.run_out {
        match request {
            run::Request::Open { conversation: opened, opening } => {
                if *opened == conversation {
                    return Some(crate::Opening {
                        activation: opening.activation,
                        ordinal: opening.ordinal,
                        llm: opening.llm.clone(),
                    });
                }
            }
            run::Request::CompletionReady { .. }
            | run::Request::MessageRefused { .. }
            | run::Request::Waiting { .. }
            | run::Request::Turn { .. }
            | run::Request::HostCall { .. }
            | run::Request::WithdrawHost { .. }
            | run::Request::Admitted { .. }
            | run::Request::Answer { .. }
            | run::Request::Say { .. }
            | run::Request::CancelJobs { .. }
            | run::Request::Yield { .. }
            | run::Request::Close { .. }
            | run::Request::Read { .. }
            | run::Request::ProbeHooks { .. }
            | run::Request::Check { .. }
            | run::Request::Abort { .. }
            | run::Request::Checking { .. }
            | run::Request::ChecksEnded { .. }
            | run::Request::Save { .. }
            | run::Request::Deliver { .. }
            | run::Request::Return { .. } => {}
        }
    }
    unreachable!("each opened fact accompanies its Open before hand-off")
}
