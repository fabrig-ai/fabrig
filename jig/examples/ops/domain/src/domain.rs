//! Copy this entry-point shape. Every child hand-off belongs to the admitted
//! decision, and its synchronous route finishes before the next entrance
//! (domain/root.md, 3–4; skein's `programming-model.md`, 7.2).
use crate::{Event, Limits, Output, Released, Store, Write};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{Admit, Engine, application, store as engine_store};
use jig_ops_domain_connectors::{Connector, number};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Decision, Env, Journal, Map, Queue, Time, Token, Wall, length::len_u64};

/// Configuration is handed to the child that owns each value.
#[derive(Clone, Debug)]
pub struct Config {
    /// Reason used by the deployment's environment-close acts.
    pub environment_closed_reason: Box<[u8]>,
    /// Grace used by the deployment's environment-close acts.
    pub environment_close_grace: skein_lib::Duration,
    /// Core rules and its children.
    pub core: core::Config,
    /// Observability owns the standing watches' delegate templates.
    pub triage_templates: Box<[observability::TriageTemplate]>,
    /// Observability owns the matching incident lead templates.
    pub lead_templates: Box<[observability::LeadTemplate]>,
    /// The infrastructure backend's available recovery promise.
    pub backend: infrastructure::Backend,
    /// Host tools supplied by the protocol configuration.
    pub tools: Box<[jig_protocol_charter::Tool]>,
    /// Charter codec endpoint names for the configured endpoint identities.
    pub charter_endpoints: Box<[jig_protocol_charter::EndpointName]>,
}

/// A refused application configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartProblem {
    Core(jig::StartProblem),
    CharterRoom(jig_protocol_charter::Unfit),
}

/// The application's admission gate, distinct from the core's start phase.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StartState {
    Unselected,
    Reported(Option<core::start::Phase>),
}

/// Children, one journal, and opaque child-requested continuation bindings.
/// No root-owned record is stored (domain/root.md, 2).
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "boundary selection, journal writes, and stop reporting are independent"
)]
pub struct Domain {
    pub(crate) deployment: [u8; 16],
    pub(crate) engine: Engine,
    engine_now: Time,
    engine_wall: Wall,
    pub(crate) stopping: bool,
    pub(crate) settling: bool,
    pub(crate) observability: observability::Domain,
    pub(crate) infrastructure: infrastructure::Domain,
    pub(crate) journal: Journal<Write, Output>,
    pub(crate) charter_endpoints: Box<[jig_protocol_charter::EndpointName]>,
    pub(crate) tools: Box<[jig_protocol_charter::Tool]>,
    pub(crate) charter_bytes: u64,
    #[cfg(test)]
    pub(crate) charter_room: jig_protocol_charter::Room,
    pub(crate) read_calls: Map<Token, crate::assemble::ReadCall>,
    pub(crate) staged_calls: Map<Token, (Box<[u8]>, crate::CallBody)>,
    next_token: u64,
    pub(crate) wrote: bool,
    pub(crate) stopped_reported: bool,
    pub(crate) conformance: bool,
    #[cfg(test)]
    pub(crate) start_phases: skein_lib::List<core::start::Phase>,
    pub(crate) start: StartState,
    pub(crate) start_failure: Option<(core::start::Phase, core::start::Failure)>,
    /// Numbering reported by the engine in this step; applied after its
    /// restore decision is accepted, so journal admission remains paired.
    pub(crate) restored_commits: Option<u64>,
}

impl Domain {
    /// Construct without issuing a request; the caller supplies the first input.
    ///
    /// # Errors
    /// The charter does not fit the hub, or the engine refuses its worker
    /// membership or connector declarations.
    pub fn new(mut config: Config, limits: &Limits) -> Result<Self, StartProblem> {
        let mut charter_room = jig_protocol_charter::Room::new(limits.charter, &limits.engine, limits.charter_bytes);
        for endpoint in &config.charter_endpoints {
            charter_room.endpoint(&endpoint.name);
        }
        for tool in &config.tools {
            charter_room.tool(0, &tool.name, &tool.description, &tool.schema);
        }
        let stock_models;
        let models = if config.core.defaults.models.is_empty() {
            stock_models = core::settings::catalogue::defaults(&config.core.settings);
            stock_models.as_ref()
        } else {
            config.core.defaults.models.as_ref()
        };
        for charter in &config.core.defaults.charters {
            if let Err(failure) = charter_room.check(charter, models) {
                return Err(StartProblem::CharterRoom(failure));
            }
        }
        assert!(limits.routes > 0, "nonempty route");
        assert!(config.environment_close_grace <= limits.engine.tasks.grace, "environment close grace bound");
        assert!(
            config.charter_endpoints.len() <= skein_lib::length::usize_of(limits.endpoints),
            "bounded codec endpoints"
        );
        for endpoint in &config.charter_endpoints {
            assert!(len_u64(endpoint.name.len()) <= limits.charter_bytes, "endpoint name bound");
        }
        let mut tool_bytes = 0_u64;
        for tool in &config.tools {
            tool_bytes = tool_bytes
                .checked_add(u64::try_from(::core::mem::size_of::<jig_protocol_charter::Tool>()).expect("tool size"))
                .expect("tool structs")
                .checked_add(len_u64(
                    tool.name
                        .len()
                        .checked_add(tool.description.len())
                        .expect("tool description")
                        .checked_add(tool.schema.len())
                        .expect("tool schema"),
                ))
                .expect("tool room");
        }
        assert!(tool_bytes <= limits.charter_bytes, "configured tools fit the charter byte bound");
        let deployment = config.core.deployment;
        let declarations = crate::translate::declarations(config.backend, limits);
        #[cfg(test)]
        let room_for_test = charter_room.clone();
        config.core.charter_room = Some(charter_room.into_sizing());
        let engine = match Engine::new(config.core, &declarations, &limits.engine) {
            Ok(engine) => engine,
            Err(problem) => return Err(StartProblem::Core(problem)),
        };
        assert!(
            limits.engine.tasks.inbox_messages
                <= observability::message_capacity(&limits.observability).expect("watch news bound"),
            "offered watch inbox fits owner message bound"
        );
        let observability = crate::translate::observability(config.triage_templates, config.lead_templates, limits);
        let infrastructure = infrastructure::Domain::new(config.backend, &limits.infrastructure).with_contract(
            jig::Connector(number(Connector::Infrastructure)),
            deployment,
            config.environment_closed_reason,
            config.environment_close_grace,
        );
        Ok(Self {
            deployment,
            engine,
            engine_now: Time::ZERO,
            engine_wall: Wall::EPOCH,
            stopping: false,
            settling: false,
            observability,
            infrastructure,
            journal: Journal::uncapped(limits.release, 0),
            charter_endpoints: config.charter_endpoints,
            tools: config.tools,
            charter_bytes: limits.charter_bytes,
            #[cfg(test)]
            charter_room: room_for_test,
            read_calls: Map::uncapped(),
            staged_calls: Map::uncapped(),
            next_token: 1,
            wrote: false,
            stopped_reported: false,
            conformance: false,
            #[cfg(test)]
            start_phases: skein_lib::List::with_capacity(32),
            start: StartState::Unselected,
            start_failure: None,
            restored_commits: None,
        })
    }

    /// Release typed host outputs and let the conformance loop drive timers.
    pub fn conformance(&mut self) {
        self.conformance = true;
    }

    /// The phase currently selected by the core's start.
    #[must_use]
    pub fn start_phase(&self) -> Option<core::start::Phase> {
        match self.start {
            StartState::Unselected => None,
            StartState::Reported(phase) => phase,
        }
    }

    /// The start's refusal with the phase it refused at.
    #[must_use]
    pub fn start_failure(&self) -> Option<(core::start::Phase, core::start::Failure)> {
        self.start_failure.clone()
    }

    /// Decisions open only when the core's cold-start script says so.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.start == StartState::Reported(None) && !self.journal.stopped() && !self.stopping
    }

    /// The iterate adapter may park once the journal and immediate work settle.
    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.journal.idle()
            && (!self.ready()
                || (core::due(&self.engine, self.engine_now, self.engine_wall, Admit::All)
                    != Some(core::Timer::Activate)
                    && core::idle(&self.engine)))
    }

    /// Reclaim child-retired slots after an iteration.
    pub fn reclaim(&mut self) {
        core::reclaim(&mut self.engine);
    }

    pub(crate) fn engine_at(&mut self, env: &Env<Limits>) -> &mut Engine {
        self.engine_now = env.now;
        self.engine_wall = env.wall;
        &mut self.engine
    }

    pub(crate) fn step_engine(&mut self, env: &Env<Limits>, input: core::Event, out: &mut Queue<core::Request>) {
        match &input {
            core::Event::Application(application::In::Stopping) => self.stopping = true,
            core::Event::Application(application::In::Settling) => self.settling = true,
            core::Event::Application(
                application::In::Act { .. }
                | application::In::Charters { .. }
                | application::In::MoveRecipes { .. }
                | application::In::StartRecurring { .. }
                | application::In::PersonTask { .. }
                | application::In::Period { .. }
                | application::In::Index { .. }
                | application::In::Recall { .. }
                | application::In::Status { .. }
                | application::In::EntranceJudged { .. },
            )
            | core::Event::Account(_)
            | core::Event::Connector(..)
            | core::Event::Host(..)
            | core::Event::Hosting(_)
            | core::Event::Party(_)
            | core::Event::Resume(_)
            | core::Event::Store(_) => {}
        }
        core::step(self.engine_at(env), &env.with(env.limits.engine), input, out);
    }

    pub(crate) fn token(&mut self) -> Token {
        let token = Token::new(self.next_token);
        self.next_token = self.next_token.checked_add(1).expect("root continuation names");
        token
    }
}

/// Synchronous hand-offs, bounded by one application's configured route room.
#[derive(Debug)]
pub(crate) enum Work {
    Event(Event),
    Engine(core::Event),
    Finish,
    Infrastructure(infrastructure::Event),
    Observability(observability::Event),
}

/// Store terminals update the journal; every other input admits one decision.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event) {
    match event {
        Event::Store(Store::Committed { number, fill }) => {
            domain.journal.committed(number);
            // The engine keeps the report if it has not adopted its runs yet.
            if !domain.journal.stopped() {
                let mut filled = Queue::uncapped();
                domain.step_engine(env, core::Event::Store(engine_store::In::Fill { bytes: fill }), &mut filled);
                assert!(filled.is_empty(), "fill reports make no requests");
            }
        }
        Event::Store(Store::Failed { number }) => domain.journal.failed(number),
        Event::Continue => decide(domain, env, Work::Finish),
        other @ (Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::Hosting(_)
        | Event::CallAnswered { .. }
        | Event::Party(_)
        | Event::Engine(_)
        | Event::Infrastructure(_)
        | Event::Observability(_)
        | Event::Host { .. }
        | Event::StagedCall { .. }
        | Event::Store(Store::Engine(_))
        | Event::Released(_)
        | Event::Restart { .. }
        | Event::Timer(_)
        | Event::ObservabilityTimer
        | Event::InfrastructureTimer
        | Event::Effect { .. }) => decide(domain, env, Work::Event(other)),
    }
}

pub(crate) fn decide(domain: &mut Domain, env: &Env<Limits>, first: Work) {
    // A stopped journal takes no decision and moves no child.
    if domain.journal.stopped() {
        return;
    }
    let mut decision = domain.journal.decide();
    domain.wrote = false;
    let stopping_finish = match &first {
        Work::Finish => domain.stopping,
        Work::Event(_) | Work::Engine(_) | Work::Infrastructure(_) | Work::Observability(_) => false,
    };
    let mut work = Queue::uncapped();
    work.push(first);
    // One entrance's finite hand-offs finish within the configured route bound.
    for _ in 0..env.limits.routes {
        let next = match work.pop() {
            Some(next) => next,
            None => {
                if !domain.ready() {
                    break;
                }
                // Coalesce projections only after ordinary hand-offs quiesce.
                let mut out = Queue::uncapped();
                core::finish(&mut domain.engine, &env.with(env.limits.engine), &mut out);
                crate::route::engine_out(domain, env, &mut decision, out, &mut work);
                let Some(next) = work.pop() else { break };
                next
            }
        };
        crate::route::work(domain, env, &mut decision, next, &mut work);
        if domain.journal.stopped() {
            // The stopped journal drops the refused decision, including its writes.
            domain.journal.accept(decision);
            return;
        }
    }
    let decision_work_finished = work.is_empty();
    assert!(decision_work_finished, "decision_work_finished: complete synchronous route");
    let mut out = Queue::uncapped();
    core::seal(&mut domain.engine, domain.wrote, &mut out);
    if stopping_finish {
        assert!(!domain.wrote && out.is_empty(), "stopping continuation makes no commit");
    }
    crate::route::engine_out(domain, env, &mut decision, out, &mut work);
    domain.journal.accept(decision);
    if let Some(commits) = domain.restored_commits.take() {
        domain.journal.restore_numbering(commits);
    }
}

/// The adapter supplies the due owner's timer; admission precedes firing it.
/// A refused new timer stays due in its owner until the backlog drains.
/// Copy this dispatch and replace only the application's connector timers.
pub fn fire(domain: &mut Domain, env: &Env<Limits>, timer: crate::Timer) {
    let event = match timer {
        crate::Timer::Core(timer) => Event::Timer(timer),
        crate::Timer::Observability => Event::ObservabilityTimer,
        crate::Timer::Infrastructure => Event::InfrastructureTimer,
    };
    let _waiting = crate::try_step(domain, env, event);
}

/// The work owed now, selected under the same admission as the root.
#[must_use]
pub fn due(domain: &Domain, env: &Env<Limits>) -> Option<Event> {
    if domain.journal.stopped() {
        return None;
    }
    if domain.stopping {
        if !core::idle(&domain.engine) {
            return Some(Event::Continue);
        }
        return None;
    }
    if !domain.ready() {
        return None;
    }
    let admit = if crate::admission::admits(domain, &env.limits) { Admit::All } else { Admit::Finishing };
    if let Some(timer) = core::due(&domain.engine, env.now, env.wall, admit) {
        return Some(Event::Timer(timer));
    }
    if let Some(at) = observability::next_deadline(&domain.observability)
        && at <= env.now
    {
        return Some(Event::ObservabilityTimer);
    }
    if let Some(at) = infrastructure::next_deadline(&domain.infrastructure)
        && at <= env.now
    {
        return Some(Event::InfrastructureTimer);
    }
    None
}

/// Iterate drains only the journal: one commit and a bounded ordered release.
pub fn release(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Output>) {
    if domain.journal.stopped() {
        if !domain.stopped_reported {
            domain.stopped_reported = true;
            if let Some((phase, failure)) = domain.start_failure.clone() {
                out.push(Output::EngineApplication(application::Out::Refused { phase, failure }));
            }
            out.push(Output::Stop);
        }
        return;
    }
    if let Some(commit) = domain.journal.commit() {
        out.push(Output::Commit { number: commit.number, writes: commit.writes });
    }
    let mut ready = Queue::uncapped();
    let _released = domain.journal.release(&mut ready);
    for _ in 0..ready.len() {
        out.push(ready.pop().expect("journal release count"));
    }
    if domain.conformance {
        return;
    }
    if domain.stopping {
        if !core::idle(&domain.engine) {
            decide(domain, env, Work::Finish);
        }
        return;
    }
    if domain.journal.idle() && domain.ready() {
        let admit = if crate::admission::admits(domain, &env.limits) { Admit::All } else { Admit::Finishing };
        let timer = core::due(&domain.engine, env.now, env.wall, admit);
        if let Some(timer @ (core::Timer::Activate | core::Timer::Advance)) = timer {
            decide(domain, env, Work::Event(Event::Timer(timer)));
        } else if !core::idle(&domain.engine) {
            // Other timers have their own delivery pass. Keep ready resumption here
            // even when such a timer masks Advance in the engine's query.
            decide(domain, env, Work::Event(Event::Timer(core::Timer::Advance)));
        } else if timers_due(domain, env) {
            decide(domain, env, Work::Finish);
        }
    }
}

fn timers_due(domain: &Domain, env: &Env<Limits>) -> bool {
    for due in [
        core::next_deadline(&domain.engine, env.now, env.wall, Admit::All),
        observability::next_deadline(&domain.observability),
        infrastructure::next_deadline(&domain.infrastructure),
    ] {
        if let Some(due) = due
            && due <= env.now
        {
            return true;
        }
    }
    false
}

pub(crate) fn write(domain: &mut Domain, decision: &mut Decision<Write, Output>, write: Write) {
    domain.wrote = true;
    decision.push_write(write);
}
pub(crate) fn held(decision: &mut Decision<Write, Output>, value: Output) {
    decision.push_held(value);
}
pub(crate) fn child(decision: &mut Decision<Write, Output>, value: Released) {
    held(decision, Output::ToChild(value));
}
pub(crate) fn now(domain: &mut Domain, value: Output) {
    domain.journal.now(value).expect("bounded door drained by each domain iteration");
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_core::test_access;

    #[test]
    fn starts_only_with_room_for_the_encoded_charter() {
        let (config, mut limits) = crate::tests::fixture_configuration(1);
        let domain = Domain::new(config.clone(), &limits).expect("stock configuration");
        let charter = &config.core.defaults.charters[0];
        let models = core::settings::catalogue::entries(&test_access::core(&domain.engine).current);
        let bound = domain.charter_room.encoded_bound(charter, &models).expect("stock charter bound");
        limits.charter_bytes = bound;
        Domain::new(config.clone(), &limits).expect("the bound fits exactly");
        let room = bound - 1;
        limits.charter_bytes = room;
        let failure = jig_protocol_charter::Unfit { charter: charter.number, bound: Some(bound), room };
        assert_eq!(Domain::new(config, &limits).unwrap_err(), StartProblem::CharterRoom(failure));
    }
}
