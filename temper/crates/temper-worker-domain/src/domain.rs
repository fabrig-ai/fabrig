//! The domain's state and its entry points (section 3). Each hands what it is
//! given to the child domain it is for, then completes the hand-offs between
//! the child domains (4.5) before it returns, routing what is for the
//! protocol layer out.
//!
//! The host is the hub, and its capabilities answer it: a hand-off goes from a
//! capability to the host, from the host to a capability, and at most once
//! more back and forth, when a capability answers a request of the host at
//! once (smith refuses a message, or its agent has gone once the hub answers
//! its last call; the checkout refuses a prepare) and the host answers the
//! engine, replies to the run or releases the workspace, which leads back to
//! it no more. smith's payloads go out by hand-out and come back as events of
//! their own, so no hand-off waits on them. This finite chain is exhausted
//! before each entry point returns.

use alloc::boxed::Box;
use jig_domain_link::{Hosting, Phase};

use jig_domain_host as host;
use skein_lib::{Env, Id, Map, Queue, Set, Slab, Time, Token};
use smith_host_domain as agent;
use temper_worker_domain_checkout as checkout;
use temper_worker_domain_tooling as tooling;

use crate::agents::{Bound, Call};
use crate::boundary::{Event, Request};
use crate::facts::Fact;
use crate::hand_out::Pending;
use crate::limits::{self, Limits};
use crate::route;
use crate::workspace::{Items, Workspace};

/// The worker domain's state: its child domains', what it keeps of each
/// agent, call, hand-out and workspace between them, and queues for what the
/// child domains emit within an entry point.
#[derive(Debug)]
pub struct Domain {
    pub(crate) host: host::Hub,
    pub(crate) fence_refusal: Option<Box<[u8]>>,
    /// Confined assignments, including those without a checkout, until their answers settle.
    pub(crate) confined: Set<(Token, Token)>,
    pub(crate) checkout: checkout::Domain,
    pub(crate) push_admits: crate::push_admission::Admits,
    pub(crate) agent: agent::Domain,
    pub(crate) tooling: tooling::Domain,
    /// Decoded job specs by the engine's run and attempt, until answered.
    pub(crate) job_specs: Map<(Token, Token), crate::jobs::Spec>,
    /// Operator evidence for hosted jobs and the entering assignment (domain/worker/jobs.md).
    pub(crate) job_evidence: Map<(Token, Token), crate::jobs::Evidence>,
    /// Owners whose job capability has not yet refused or gone.
    pub(crate) jobs: Map<Token, Token>,
    /// The agents smith started, by their runs' tokens.
    pub(crate) agents: Map<Token, Bound>,
    /// Decoded call names until smith's process reports Started or Gone.
    pub(crate) starting_models: Map<Token, Box<[crate::hand_out::ModelName]>>,
    /// No-room starts whose first hub answers have yet to be routed.
    pub(crate) no_room_starts: Set<(Token, Token)>,
    /// The runs' calls in flight, by their runs' tokens and smith's callbacks.
    pub(crate) calls: Map<(Token, Token), Call>,
    /// The hand-outs out, oldest first.
    pub(crate) pending: Queue<Pending>,
    /// The ends of agents that went with hand-outs still out, with their
    /// detail.
    pub(crate) gone: Map<Token, Box<[u8]>>,
    /// Agents already reported gone whose hub attempts still await relays or workspace work.
    pub(crate) ending_agents: Set<Token>,
    /// The workspaces the host asked for, until the checkout has released
    /// them.
    pub(crate) workspaces: Slab<Workspace>,
    /// Each run's workspace items, until the engine has its answer, by the
    /// token the root names them by to the hub, and by the engine's names
    /// for the run and the attempt.
    // Keep the larger item records out of the tree nodes.
    pub(crate) items: Map<Token, Box<Items>>,
    pub(crate) items_by_run: Map<(Token, Token), Token>,
    /// The token the next items are named by.
    pub(crate) next_items: u64,
    /// Workspaces being prepared, by the host's token for their run.
    pub(crate) preparing: Map<Token, Id<Workspace>>,
    /// What each child domain emits in an entry point, until it is routed.
    /// Empty between entry points.
    pub(crate) host_out: Queue<host::Request>,
    pub(crate) checkout_out: Queue<checkout::Request>,
    pub(crate) agent_out: Queue<agent::Output>,
    pub(crate) tooling_out: Queue<tooling::Request>,
    /// Told to shut down, and not stopped yet.
    pub(crate) stopping: bool,
    /// Shutdown's current-turn grace, armed once.
    pub(crate) drain_at: Option<Time>,
    /// A link drain's bound, dropped when resumed, drained or told to stop.
    pub(crate) link_drain_at: Option<Time>,
    /// Whole stop bound from shutdown; the service abandons at it.
    pub(crate) stop_at: Option<Time>,
    /// Per-attempt rest-of-bound deadlines, retained through reconnects.
    pub(crate) contact_stops: Map<Token, crate::stopping::ContactStop>,
    /// The channel to the engine has stayed down past the grace since it was
    /// last ready.
    pub(crate) past: bool,
    /// smith's facts handed out to be decoded, not back yet.
    pub(crate) facts_out: u32,
    /// The runs' facts left undecoded when the worker stopped.
    activity_dropped: u64,
    /// Answers given up by a worker shutting down out of reach.
    answers_abandoned: u64,
    facts: Queue<Fact>,
    lost: u64,
}

impl Domain {
    /// Before serving, record why starts that rely on the fence must be refused.
    pub fn refuse_without_fence(&mut self, detail: Box<[u8]>) {
        self.fence_refusal = Some(detail);
    }

    #[must_use]
    pub const fn fence_unavailable(&self) -> bool {
        self.fence_refusal.is_some()
    }

    /// The hosted attempt, its assigned confinement and the start smith holds until the agent opens.
    #[must_use]
    pub fn spawning(&self, owner: Token) -> Option<(Hosting, bool, &agent::Start)> {
        let (client, start) = self.agent.spawning(owner)?;
        let hosting = self.host.hosting(client)?;
        Some((hosting, self.confined.contains(&(hosting.run, hosting.attempt)), start))
    }

    /// The store borrowed by a prepared run's repository in the start's directory order.
    #[must_use]
    pub fn prepared_store(&self, directory: Token, repository: u32) -> Option<Token> {
        crate::workspace::prepared_store(self, directory, repository)
    }

    /// The items' hook ceiling in seconds for an agent start's held checkout.
    #[must_use]
    pub fn hook_timeout_ceiling(&self, run: Token, directory: Token) -> Option<u32> {
        crate::workspace::hook_timeout_ceiling(self, run, directory)
    }

    /// Entries between the root's children. Child outputs are empty between
    /// entry points, since each completes its hand-offs; payload hand-outs
    /// remain pending until their ordered returns.
    #[must_use]
    pub fn backlog(&self) -> u32 {
        self.host_out
            .len()
            .saturating_add(self.checkout_out.len())
            .saturating_add(self.agent_out.len())
            .saturating_add(self.tooling_out.len())
            .saturating_add(self.pending.len())
    }

    /// Unanswered hosted attempts, read once by a world's completion referee.
    /// Answered attempts awaiting acknowledgement are parked, not live work.
    #[must_use]
    pub fn hosting(&self) -> skein_lib::List<Hosting> {
        let mut owners = Set::with_capacity(self.host.hosted());
        for (owner, _) in &self.preparing {
            owners.insert(*owner).expect("one owner per hosted slot");
        }
        for (owner, _) in &self.agents {
            owners.insert(*owner).expect("one owner per hosted slot");
        }
        for (owner, _) in &self.jobs {
            owners.insert(*owner).expect("one owner per hosted slot");
        }
        // Output can still hold an attempt after its workspace or process settles.
        for (_, spec) in &self.job_specs {
            if let Some(owner) = spec.output_owner() {
                owners.insert(owner).expect("one owner per hosted slot");
            }
        }
        for pending in &self.pending {
            owners.insert(pending.owner()).expect("one owner per hosted slot");
        }
        for (owner, _) in &self.gone {
            owners.insert(*owner).expect("one owner per hosted slot");
        }
        for owner in &self.ending_agents {
            owners.insert(*owner).expect("one owner per hosted slot");
        }
        let mut runs = skein_lib::List::with_capacity(self.host.unanswered());
        let mut seen = Set::with_capacity(self.host.unanswered());
        for owner in &owners {
            if let Some(hosting) = self.host.hosting(*owner)
                && hosting.phase != Phase::Answered
            {
                seen.insert((hosting.run, hosting.attempt)).expect("one identity per unanswered attempt");
                runs.push(hosting).expect("one record per unanswered attempt");
            }
        }
        if runs.len() < self.host.unanswered() {
            // Once its agent and hand-outs are gone, an unanswered run can only
            // be finishing its workspace. Items retain its engine identity until
            // acknowledgement; answered slots are deliberately not obligations.
            let mut answered = Set::with_capacity(self.host.kept_answers());
            for index in 0..self.host.kept_answers() {
                let (run, attempt) = match self.host.answer_at(index) {
                    Some(host::LinkUp::Answer { run, attempt, .. } | host::LinkUp::JobAnswer { run, attempt, .. }) => {
                        (run, attempt)
                    }
                    Some(host::LinkUp::Output { .. }) => continue,
                    Some(
                        host::LinkUp::UsageRead { .. }
                        | host::LinkUp::ListRead { .. }
                        | host::LinkUp::Piece { .. }
                        | host::LinkUp::Background { .. }
                        // jig/docs/design/domain/hosts/hub.md, 7, Paused over the link.
                        | host::LinkUp::Guides { .. }
                        | host::LinkUp::Paused { .. }
                        | host::LinkUp::Draining
                        | host::LinkUp::Logins { .. }
                        | host::LinkUp::SignedOut { .. }
                        | host::LinkUp::Activity { .. }
                        | host::LinkUp::Unauthorized { .. }
                        | host::LinkUp::Usage { .. }
                        | host::LinkUp::Limited { .. }
                        | host::LinkUp::AccountRefused { .. }
                        | host::LinkUp::Part { .. }
                        | host::LinkUp::Turn { .. }
                        | host::LinkUp::Ask { .. }
                        | host::LinkUp::Call { .. }
                        | host::LinkUp::Model { .. },
                    )
                    | None => unreachable!("retained answer position"),
                };
                answered.insert((run, attempt)).expect("one answer per slot");
            }
            for ((run, attempt), _) in &self.items_by_run {
                if self.host.is_hosting(*run, *attempt)
                    && !answered.contains(&(*run, *attempt))
                    && !seen.contains(&(*run, *attempt))
                {
                    seen.insert((*run, *attempt)).expect("one identity per unanswered attempt");
                    runs.push(Hosting { run: *run, attempt: *attempt, phase: Phase::Ending })
                        .expect("one record per unanswered attempt");
                }
            }
        }
        assert_eq!(runs.len(), self.host.unanswered(), "every unanswered attempt has a root owner");
        runs
    }

    /// A domain with room for `limits`, which [`crate::valid`] accepts, and
    /// job kinds accepted by the tooling capability (temper/docs/design/domain/worker/jobs.md).
    ///
    /// # Panics
    /// Panics if the kinds do not fit the job capability's limits.
    #[must_use]
    pub fn new(limits: &Limits, kinds: Box<[tooling::Kind]>) -> Domain {
        let slots = limits.host.slots;
        let agents = limits.agent.agents;
        Domain {
            host: host::Hub::new(&limits.host),
            fence_refusal: None,
            confined: Set::with_capacity(slots.saturating_add(1)),
            checkout: checkout::Domain::new(&limits.checkout),
            push_admits: crate::push_admission::Admits::new(slots),
            agent: agent::Domain::new(&limits.agent),
            tooling: tooling::Domain::new(&limits.tooling, kinds).expect("the root's job kinds fit its limits"),
            job_specs: Map::with_capacity(slots.saturating_add(1)),
            job_evidence: Map::with_capacity(slots.saturating_add(1)),
            jobs: Map::with_capacity(slots),
            agents: Map::with_capacity(agents),
            starting_models: Map::with_capacity(slots),
            no_room_starts: Set::with_capacity(slots),
            calls: Map::with_capacity(agents.checked_mul(limits.agent.calls).expect("valid accepted the calls")),
            pending: Queue::uncapped(),
            gone: Map::with_capacity(agents),
            ending_agents: Set::with_capacity(slots),
            workspaces: Slab::with_capacity(slots),
            items: Map::with_capacity(slots.saturating_add(1)),
            items_by_run: Map::with_capacity(slots.saturating_add(1)),
            next_items: 1,
            preparing: Map::with_capacity(slots),
            host_out: Queue::uncapped(),
            checkout_out: Queue::uncapped(),
            agent_out: Queue::uncapped(),
            tooling_out: Queue::uncapped(),
            stopping: false,
            drain_at: None,
            link_drain_at: None,
            stop_at: None,
            contact_stops: Map::with_capacity(slots),
            past: false,
            facts_out: 0,
            activity_dropped: 0,
            answers_abandoned: 0,
            facts: Queue::with_capacity(limits::facts(limits).expect("valid accepted the limits")),
            lost: 0,
        }
    }

    /// The host child domain, for a world to look at.
    #[must_use]
    pub const fn host(&self) -> &host::Hub {
        &self.host
    }

    /// Apply the machine's capacity before checkout or program admission.
    pub fn set_local_places(&mut self, places: u32, env: &Env<Limits>, out: &mut Queue<Request>) {
        self.host.set_local_places(places, &mut self.host_out);
        route::hand_off(self, env, out);
    }

    /// The checkout child domain, for a world to look at.
    #[must_use]
    pub const fn checkout(&self) -> &checkout::Domain {
        &self.checkout
    }

    /// Restore the workspaces the protocol start kept for their runs.
    pub fn restore_workspaces(&mut self, marks: Box<[checkout::git::Kept]>) {
        self.checkout.restore_workspaces(marks);
    }

    /// Restore the bases and copy strategy the git component found at startup.
    pub fn restore_bases(&mut self, bases: Box<[checkout::bases::Kept]>, copies: checkout::bases::Copies) {
        self.checkout.restore_bases(bases, copies);
    }

    /// Keep matching clones when an idle checkout workspace is evicted.
    pub fn reuse_workspaces(&mut self) {
        self.checkout.reuse_workspaces();
    }

    /// The agent child domain, for a world to look at.
    #[must_use]
    pub const fn agent(&self) -> &agent::Domain {
        &self.agent
    }

    /// Workspaces the host asked for that the checkout has not released,
    /// released ones included until they are reclaimed.
    #[must_use]
    pub const fn workspaces(&self) -> u32 {
        self.workspaces.len()
    }

    /// Turns the hub keeps until the engine acknowledges them.
    #[must_use]
    pub fn retained_turns(&self) -> u32 {
        self.host.retained_turns()
    }

    /// Answers the hub keeps until the engine acknowledges them.
    #[must_use]
    pub fn kept_answers(&self) -> u32 {
        self.host.kept_answers()
    }

    /// Turns and answers given up by a worker shutting down with the engine
    /// out of reach past the grace, since the domain was made.
    #[must_use]
    pub const fn abandoned(&self) -> u64 {
        self.host.turns_abandoned().saturating_add(self.answers_abandoned)
    }

    /// When the earliest agent, source-check, output or root stop alarm falls due.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        [
            self.agent.next_deadline(),
            self.host.next_deadline(),
            crate::jobs::output::deadline(self),
            crate::jobs::warm::next(self),
            crate::stopping::next(self),
            crate::reds::next(self),
            self.push_admits.next(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Whether an alarm is due at `now`. The loop calls [`fire`] while one is.
    #[must_use]
    pub fn is_due(&self, now: Time) -> bool {
        self.agent.is_due(now)
            || host::sources_due(&self.host, now)
            || crate::jobs::output::due(self, now)
            || crate::jobs::warm::due(self, now)
            || crate::stopping::due(self, now)
            || crate::reds::due(self, now)
            || crate::push_admission::is_due(self, now)
    }

    /// Whether the domain has work of its own: the host has runs to cancel,
    /// one at a time, or the worker, shutting down, has nothing left and is
    /// to say so. While it has, the loop calls [`resume`] at the start of the
    /// domain's stage, before its input events, and after the reclaim point.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.host.is_ready() || self.delivered() || self.out_of_reach()
    }

    /// Shutting down, with no agent, hand-out or workspace left.
    fn settled(&self) -> bool {
        self.stopping
            && self.agent.agents() == 0
            && self.jobs.is_empty()
            && self.pending.is_empty()
            && self.workspaces.is_empty()
    }

    /// Settled, with no run left and every turn and answer acknowledged.
    fn delivered(&self) -> bool {
        self.settled() && self.host.hosted() == 0 && self.host.retained_turns() == 0
    }

    /// Settled, with no run left to answer and the engine out of reach past
    /// the grace (`domain/worker/README.md`, section 2; jig's `domain/hosts/hub.md`,
    /// 7): what is kept is given up.
    fn out_of_reach(&self) -> bool {
        self.settled() && self.past && self.host.unanswered() == 0
    }

    /// The oldest fact not drained yet, a child domain's.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }

    /// How many facts were dropped for want of room, the child domains'
    /// included.
    #[must_use]
    pub fn facts_lost(&self) -> u64 {
        self.lost
            .saturating_add(self.host.facts_lost())
            .saturating_add(self.checkout.facts_lost())
            .saturating_add(self.agent.facts_lost())
    }

    /// How many of the runs' facts were dropped: for want of room, or still
    /// out to be decoded when the worker stopped.
    #[must_use]
    pub const fn activity_lost(&self) -> u64 {
        self.host.activity_lost().saturating_add(self.activity_dropped)
    }

    /// The assigned kind and its verb, until the service takes the job's evidence (domain/worker/jobs.md).
    #[must_use]
    pub fn job_kind(&self, run: Token, attempt: Token) -> Option<(u32, Box<[u8]>)> {
        let evidence = self.job_evidence.get(&(run, attempt))?;
        if evidence.noted {
            return None;
        }
        let verb = self.tooling.verb(evidence.kind);
        Some((evidence.kind.0, verb))
    }

    /// The job's explicit time cut, if any, for its operator note.
    #[must_use]
    pub fn job_time_cut(&self, run: Token, attempt: Token) -> Option<&[u8]> {
        self.job_evidence.get(&(run, attempt))?.cut.as_deref()
    }

    /// Take a job's operator evidence once, outside facts, results and turns (domain/worker/jobs.md).
    pub fn job_why(&mut self, run: Token, attempt: Token) -> Option<Box<[u8]>> {
        let evidence = self.job_evidence.get_mut(&(run, attempt))?;
        if evidence.cut.is_some() || evidence.publication.is_some() {
            // Keep the prefixed failure detail or typed receipt until acknowledgement.
            if evidence.noted {
                return None;
            }
            evidence.noted = true;
            return evidence.why.clone();
        }
        self.job_evidence.remove(&(run, attempt))?.why
    }

    /// The reclaim point: frees what closed in this iteration.
    pub fn reclaim(&mut self) {
        self.host.reclaim();
        self.checkout.reclaim();
        self.agent.reclaim();
        self.workspaces.reclaim();
    }
}

/// Keeps `fact` if there is room for it, and counts it otherwise.
fn keep(domain: &mut Domain, fact: Fact) {
    if domain.facts.try_push(fact).is_err() {
        domain.lost = domain.lost.saturating_add(1);
    }
}

/// Handles one event, completing its hand-offs before returning.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    route::event(domain, env, event, out);
    settle(domain, env, out);
}

/// Fires alarms due at `env.now`, completing their
/// hand-offs before returning. A stage fires its alarms after its input events, so
/// progress that arrived in the same iteration wins over a deadline that
/// passed while the loop waited.
pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if domain.agent.is_due(env.now) {
        agent::fire(&mut domain.agent, &route::agent_env(env), &mut domain.agent_out);
    }
    crate::reds::fire(domain, env);
    crate::jobs::output::fire(domain, env);
    crate::jobs::warm::fire(domain, env, out);
    crate::push_admission::fire(domain, env, out);
    host::fire_sources(&mut domain.host, &route::host_env(env), &mut domain.host_out);
    settle(domain, env, out);
    crate::stopping::fire(domain, env, out);
    settle(domain, env, out);
}

/// Cancels one run the host has on its ready list, or stops when shutdown
/// finishes, completing its hand-offs before returning.
pub fn resume(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    host::resume(&mut domain.host, &route::host_env(env), &mut domain.host_out);
    settle(domain, env, out);
}

/// Completes the hand-offs, sends the runs' activity on, says the worker has
/// stopped once it has, then gathers the facts.
fn settle(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    route::hand_off(domain, env, out);
    crate::agents::forget_answered(domain);
    for _ in 0..env.limits.host.told {
        let Some(activity) = domain.host.pop_activity() else {
            break;
        };
        out.push(Request::Link(activity));
    }
    stop(domain, out);
    gather(domain, &env.limits);
}

/// A worker shutting down stops once the engine has every turn and answer,
/// or, out of reach past the grace with no run left to answer, gives up what
/// it keeps, counted. The runs' facts still out are dropped, counted: they
/// are best effort.
fn stop(domain: &mut Domain, out: &mut Queue<Request>) {
    if !domain.delivered() {
        if !domain.out_of_reach() {
            return;
        }
        give_up(domain);
    }
    domain.activity_dropped = domain.activity_dropped.saturating_add(u64::from(domain.facts_out));
    domain.facts_out = 0;
    domain.stopping = false;
    domain.drain_at = None;
    domain.stop_at = None;
    out.push(Request::Stop);
}

pub(crate) fn give_up(domain: &mut Domain) {
    domain.host.give_up_turns();
    domain.answers_abandoned = domain.answers_abandoned.saturating_add(u64::from(domain.host.kept_answers()));
}

/// Drains the child domains' facts into the domain's own queue, counting what
/// does not fit.
fn gather(domain: &mut Domain, limits: &Limits) {
    for _ in 0..limits.host.facts {
        let Some(fact) = domain.host.pop_fact() else {
            break;
        };
        keep(domain, Fact::Host { fact });
    }
    for _ in 0..limits.checkout.facts {
        let Some(fact) = domain.checkout.pop_fact() else {
            break;
        };
        keep(domain, Fact::Checkout { fact });
    }
    for _ in 0..limits.agent.facts {
        let Some(fact) = domain.agent.pop_fact() else {
            break;
        };
        keep(domain, Fact::Agent { fact });
    }
}
