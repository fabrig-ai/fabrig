//! Ops's root and connector bindings for jig's conformance loop (domain/testing.md, 5).
mod application;
pub(crate) mod config;
pub use config::chat;
pub(crate) use config::own_worker_limits;
#[cfg(test)]
mod creating;
mod documents;
mod observations;
mod protocol;
mod scripts;
pub use scripts::agent_bounds;
mod scenarios;
pub(crate) use scenarios::reads::point;
pub(crate) mod store;
mod systems;

use crate::worker::Worker;
use jig_conformance::referee as r;
use jig_conformance::{Application, Clock, Input, Output, core::peers};
use jig_domain_accounts as accounts;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_core::engine::application as application_port;
use jig_domain_core::engine::host::{Assemble, Hosting};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_ops_domain as root;
use jig_ops_domain_infrastructure as infra;
use jig_ops_domain_observability as obs;
use jig_ops_fake_production as production;
pub use observations::Store;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
pub use systems::Systems;

/// Ops-specific stories beside the shared adversarial scenarios.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Story {
    Alert,
    Night,
    Environment,
}

/// One prepared configuration supplies every independent cold domain.
#[derive(Clone, Debug)]
pub struct Config {
    pub seed: u64,
    pub story: Story,
    limits: root::Limits,
    configuration: std::rc::Rc<root::Config>,
    documents: bool,
    client_backed: bool,
    close_grant: bool,
    close_grace: Option<Duration>,
    scenario: Option<jig_conformance::scenarios::Scenario>,
}

impl Config {
    /// Prepare immutable rules once; every cold domain consumes its own clone.
    #[must_use]
    pub fn new(seed: u64, story: Story) -> Self {
        let (configuration, limits) = config::root_for(seed, story == Story::Environment);
        Self {
            seed,
            story,
            limits,
            configuration: std::rc::Rc::new(configuration),
            documents: false,
            client_backed: false,
            close_grant: true,
            close_grace: None,
            scenario: None,
        }
    }

    /// Omit the deployment close grant while preserving the same story.
    #[must_use]
    pub fn without_close_grant(mut self) -> Self {
        self.close_grant = false;
        self
    }

    /// Set the deployment's grace for closing an environment's chat.
    #[must_use]
    pub fn with_close_grace(mut self, grace: Duration) -> Self {
        self.close_grace = Some(grace);
        self
    }

    /// Replace only the on-call person with clients; retain scripted hosts and systems.
    #[must_use]
    pub fn client_backed(mut self) -> Self {
        self.client_backed = true;
        // A public task page watches its frame, task, plan, chips and live turn,
        // with application parts beside them. The inline person watched none.
        self.limits.engine.views.watchers = 32;
        self.limits.engine.views.watchers_per_party = 32;
        self.limits.engine.views.runs = 8;
        // A closing plan can require final reads for its shown cards and header
        // together. Match this client's declared simultaneous read capacity.
        self.limits.engine.load_slots = 32;
        self
    }

    /// The joint client story's finite recovery profile. Its actual owner
    /// deadline remains committed before every attempt (domain/connectors-effects.md, 1.3).
    #[must_use]
    pub fn client_recovery(mut self) -> Self {
        self.limits.infrastructure.retry_after_seconds = 1;
        self.limits.engine.fleet.grace = Duration::from_secs(1);
        self
    }

    /// The exact finite engine bounds used by this fixture.
    #[must_use]
    pub fn limits(&self) -> &root::Limits {
        &self.limits
    }

    /// Bound the retained connector answers for an application-request story.
    #[must_use]
    pub fn application_answers(mut self, count: u32) -> Self {
        self.limits.infrastructure.proposals = count;
        self
    }
}

/// Outside party state and evidence survive domain crashes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent account, sign-in, application-request and document peers progress separately"
)]
pub struct Peers {
    pub(crate) observer: jig_conformance::core::Observer,
    applied: u64,
    observed: Vec<r::Observed>,
    application_observed: Vec<r::Observed>,
    application_requests: bool,
    pub sign_in: Option<u64>,
    account_ready: bool,
    party: jig_fake_parties::Party,
    scenario: Option<scenarios::State>,
    role_widened: bool,
    pub results: Vec<u64>,
    delivered_results: std::collections::BTreeSet<u64>,
    pending_results: Vec<(u64, u64, u64)>,
    pub assignments: Vec<(u64, u64)>,
    pub entries: Vec<(u64, u16)>,
    pub accepted: Vec<u64>,
    pub replies: u64,
    pub application_answers: Vec<infra::ApplicationOutcome>,
    pub close_answers: Vec<people::Outcome>,
    pub documents: Vec<(u64, root::ClientDocument)>,
    pub ended_documents: Vec<u64>,
    pub lead_commits: Vec<(u64, obs::Incident, obs::Delegation)>,
    document_story: bool,
    client_documents: bool,
    watched_documents: std::collections::BTreeSet<u64>,
    document_rows: Vec<(u64, root::Record)>,
    pending_document_effects: Vec<infra::SystemRequest>,
    worker: Worker,
    agents: scripts::Agents,
    protocol: crate::protocol::Stand,
    pub call_answers: Vec<(bool, Box<[u8]>)>,
    asked_accept: std::collections::BTreeSet<(u64, u64)>,
}

/// Released root outputs and receipts observed in a whole committed transaction.
#[derive(Debug)]
pub enum Delivery {
    Root(Box<root::Output>),
    Results { commit: u64, rows: Vec<(u64, u64)> },
}

// The most held of this world's stories, all binaries counting:
// 14,778,622 bytes at jig 4cd5d46966, in
// application_documents::a_remediations_panel_says_restarting_then_waiting_for_healthy
// and application_documents::an_incidents_subject_follows_an_alert_to_its_resolution.
// A ceiling, a quarter above, rounded up to two significant digits
// (skein's testing-strategy.md, 6); it moves by hand only in the commit
// of a real change that passes it, never on a type's size.
const OPS_HEAP_CEILING: u64 = 19_000_000;

/// The real ops root and its independent production; no surrogate engine.
pub struct Ops;

fn env(config: &Config, clock: Clock) -> Env<root::Limits> {
    Env { now: Time::from_nanos(clock.now), wall: Wall::from_nanos(clock.now), limits: config.limits }
}

fn infrastructure_input(event: infra::SystemEvent) -> Input<root::Event> {
    Input::Event(root::Event::Infrastructure(infra::Event::System(event)))
}

impl Application for Ops {
    type Domain = root::Domain;
    type Store = Store;
    type Config = Config;
    type PeerSetup = jig_conformance::core::Observer;
    type Systems = Systems;
    type Peers = Peers;
    type Event = root::Event;
    type Delivery = Delivery;

    fn build(config: &Config) -> root::Domain {
        let mut configuration = config.configuration.as_ref().clone();
        if !config.close_grant {
            configuration.core.grants = Box::new([]);
        }
        if let Some(grace) = config.close_grace {
            configuration.environment_close_grace = grace;
        }
        root::Domain::new(configuration, &config.limits).expect("fixture core configuration")
    }
    fn rehearse(domain: &mut root::Domain) {
        domain.rehearse();
    }
    fn rehearsed(domain: &root::Domain) -> bool {
        domain.rehearsed()
    }
    fn refused(domain: &root::Domain) -> Option<String> {
        domain.start_failure().map(|(_, failure)| format!("{failure:?}"))
    }
    fn start_phase(domain: &root::Domain) -> String {
        match domain.start_phase() {
            Some(phase) => format!("{phase:?}"),
            None => "none".into(),
        }
    }
    fn systems(_: &Config, _: u64) -> Systems {
        let mut production = production::Production::new(0, production::Backend::Fake);
        production.add_service(production::ServiceName::new("production", "checkout"), "v2", 3);
        production.add_service(production::ServiceName::new("staging", "checkout"), "v2", 3);
        production.set_pool_quota("staging", 5);
        Systems { production, now: 0 }
    }
    fn bootstrap(config: &Config) -> (Store, Self::PeerSetup) {
        (Store::default(), observations::observer(&config.configuration, config.story == Story::Environment))
    }
    fn peers(config: &Config, _: u64, setup: &Self::PeerSetup) -> Peers {
        Peers {
            observer: setup.clone(),
            applied: 0,
            observed: Vec::new(),
            application_observed: Vec::new(),
            application_requests: false,
            sign_in: None,
            account_ready: false,
            party: jig_fake_parties::Party::new(
                1,
                jig_fake_parties::Role::Member,
                100,
                if config.client_backed {
                    Box::new([])
                } else {
                    Box::new([jig_fake_parties::Act::SignIn { provider: 0, subject: 7_u64.to_be_bytes().into() }])
                },
            ),
            scenario: config.scenario.map(scenarios::State::new),
            role_widened: false,
            results: Vec::new(),
            delivered_results: std::collections::BTreeSet::new(),
            pending_results: Vec::new(),
            assignments: Vec::new(),
            entries: Vec::new(),
            accepted: Vec::new(),
            replies: 0,
            application_answers: Vec::new(),
            close_answers: Vec::new(),
            documents: Vec::new(),
            ended_documents: Vec::new(),
            document_story: config.documents,
            client_documents: config.client_backed,
            watched_documents: std::collections::BTreeSet::new(),
            document_rows: Vec::new(),
            lead_commits: Vec::new(),
            pending_document_effects: Vec::new(),
            worker: Worker::new(&config.configuration, &config.limits),
            agents: {
                let run = &config.configuration.core.defaults.charters[0].policy;
                scripts::Agents::new(
                    config.client_backed,
                    config.story == Story::Environment,
                    run.waiting,
                    run.call_timeout,
                )
            },
            protocol: crate::protocol::Stand::new(&config.limits),
            call_answers: Vec::new(),
            asked_accept: std::collections::BTreeSet::new(),
        }
    }
    fn policy(peers: &Peers) -> &r::Policy {
        &peers.observer.referee.policy
    }
    fn start(config: &Config, store: &mut Store) -> Vec<root::Event> {
        if store.rows.is_empty() {
            store.rows = store::account_rows(&config.configuration.core.settings.llm_providers);
        }
        vec![root::Event::Restart { pending: false }]
    }
    fn cold(peers: &mut Peers, store: &Store, clock: Clock) -> Result<(), r::Violation> {
        peers.observer.cold(clock.now, &observations::core_store(store)).map_err(finding)?;
        peers.account_ready = false;
        peers.asked_accept.clear();
        peers.role_widened = false;
        peers.worker.cold();
        peers.agents.clear();
        if let Some(state) = &mut peers.scenario {
            state.cold();
        }
        peers.protocol.clear();
        Ok(())
    }
    fn timers(_: &Config) -> Vec<root::Event> {
        vec![
            root::Event::Timer(core::Timer::Tasks),
            root::Event::Timer(core::Timer::People),
            root::Event::Timer(core::Timer::Fleet),
            root::Event::Timer(core::Timer::Account),
            root::Event::Timer(core::Timer::Brief),
            root::Event::Timer(core::Timer::Answers),
            root::Event::ObservabilityTimer,
            root::Event::InfrastructureTimer,
        ]
    }
    fn step(domain: &mut root::Domain, config: &Config, clock: Clock, input: Input<root::Event>) {
        let event = match input {
            Input::Event(event) => event,
            Input::Committed(number) => root::Event::Store(root::Store::Committed { number, fill: 0 }),
            Input::Failed(number) => root::Event::Store(root::Store::Failed { number }),
        };
        root::step(domain, &env(config, clock), event);
    }
    fn release(domain: &mut root::Domain, config: &Config, clock: Clock) -> Vec<Output<root::Write, Delivery>> {
        let mut queue = Queue::with_capacity(256);
        root::release(domain, &env(config, clock), &mut queue);
        let mut outputs = Vec::new();
        while let Some(output) = queue.pop() {
            match output {
                root::Output::Commit { number, mut writes } => {
                    let mut rows = Vec::new();
                    let mut results = Vec::new();
                    while let Some(write) = writes.pop() {
                        rows.push(match write {
                            root::Write::Wires => continue,
                            root::Write::Save(row) => {
                                if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(parent))) = &row {
                                    for word in &parent.inbox {
                                        if let (tasks::MessageKind::Result(_), tasks::Party::Task(child)) =
                                            (&word.kind, word.from)
                                        {
                                            results.push((child, parent.number));
                                        }
                                    }
                                }
                                root::Write::Save(row)
                            }
                            root::Write::DropHistory { task } => root::Write::DropHistory { task },
                            root::Write::DropTranscript { task } => root::Write::DropTranscript { task },
                            root::Write::CopySettingsRevision(_) => {
                                unreachable!("this scripted ops world restarts with identical defaults")
                            }
                            root::Write::Erase(key) => root::Write::Erase(key),
                        });
                    }
                    outputs.push(Output::Commit { number, writes: rows.into_boxed_slice() });
                    if !results.is_empty() {
                        outputs.push(Output::Deliver(Delivery::Results { commit: number, rows: results }));
                    }
                }
                root::Output::Stop => outputs.push(Output::Stop),
                other @ (root::Output::ApplicationDocument { .. }
                | root::Output::ApplicationRead { .. }
                | root::Output::IncidentAssociationRefused { .. }
                | root::Output::Application { .. }
                | root::Output::ConnectorLoad(_)
                | root::Output::Store(_)
                | root::Output::Party(_)
                | root::Output::PartyNow(_)
                | root::Output::Account(_)
                | root::Output::Observability(_)
                | root::Output::Infrastructure(_)
                | root::Output::Read { .. }
                | root::Output::Host { .. }
                | root::Output::ToChild(_)
                | root::Output::Assemble(_)
                | root::Output::EngineApplication(_)
                | root::Output::ProjectMade { .. }) => outputs.push(Output::Deliver(Delivery::Root(Box::new(other)))),
            }
        }
        outputs
    }
    fn inbound(peers: &mut Peers, store: &Store, clock: Clock, event: &mut root::Event) -> Result<(), r::Violation> {
        if let root::Event::Engine(core::Event::Hosting(Hosting::Act { act, .. })) = event
            && let ops::Actor::Run { call, .. } = act.by
            && let [op] = act.ops.as_slice()
        {
            peers.observer.run_act(|| observations::core_store(store), clock.now, call, op).map_err(finding)?;
        } else if let root::Event::Party(input) = event {
            peers.observer.inbound_party(|| observations::core_store(store), clock.now, input).map_err(finding)?;
        }
        if let root::Event::Host { input: core::engine::host::In::Call(call), .. } = event
            && let core::engine::host::Decoded::Act { completion, position, op, .. } = &call.decoded
        {
            let key = core::CallKey {
                task: call.run.raw(),
                attempt: call.attempt.raw(),
                completion: *completion,
                position: *position,
            };
            peers.observer.run_act(|| observations::core_store(store), clock.now, key, op).map_err(finding)?;
        }
        if let root::Event::Effect { key, proposal: Some(_), .. } = event {
            let observations = peers.observer.intents.propose(*key);
            peers.application_observed.extend(observations);
        }
        if let Some(observed) = application::requested(store, event) {
            peers.application_requests = true;
            peers.application_observed.push(observed);
        }
        Ok(())
    }

    #[expect(clippy::too_many_lines, reason = "each outside output has an exhaustive adapter")]
    fn deliver(
        peers: &mut Peers,
        systems: &mut Systems,
        store: &mut Store,
        clock: Clock,
        delivery: Delivery,
    ) -> Result<Vec<Input<root::Event>>, r::Violation> {
        let delivery = match delivery {
            Delivery::Root(mut root) => {
                if let root::Output::Party(value) = root.as_mut() {
                    peers.observer.party_delivered(clock.now, value).map_err(finding)?;
                } else if let root::Output::Assemble(held @ Assemble::Answer { .. }) = root.as_ref() {
                    peers.observer.assembled(clock.now, held).map_err(finding)?;
                } else if let root::Output::EngineApplication(
                    report @ (jig_domain_core::engine::application::Out::Acted { .. }
                    | jig_domain_core::engine::application::Out::Drained
                    | jig_domain_core::engine::application::Out::Restarting { .. }),
                ) = root.as_ref()
                {
                    peers.observer.application_delivered(clock.now, report).map_err(finding)?;
                }
                *root
            }
            Delivery::Results { commit, rows } => {
                for (task, parent) in rows {
                    peers.pending_results.push((commit, task, parent));
                }
                return Ok(Vec::new());
            }
        };
        scenarios::delivered(peers, store, &delivery);
        if peers.scenario.is_some()
            && let Some(event) = scenarios::reads::load(store, &delivery)
        {
            return Ok(vec![Input::Event(event)]);
        }

        Ok(match delivery {
            root::Output::Application { to, outcome } => {
                peers.application_observed.push(r::Observed::ApplicationAnswered {
                    reply: to.into_token().raw(),
                    connector: 2,
                    outcome: application::encoded(&outcome),
                });
                peers.application_answers.push(outcome);
                Vec::new()
            }
            root::Output::ToChild(child) => {
                if let root::Released::Connector(_, jig_domain_contract::Released::Answered { outcome, .. }) = &child {
                    peers.close_answers.push(outcome.clone());
                }
                vec![Input::Event(root::Event::Released(child))]
            }
            root::Output::Host { channel, output } => {
                peers.protocol.forget_relay(channel, &output);
                if let root::HostOutput::Link(jig_domain_host::LinkDown::Assign { assignment }) = &output {
                    let task = assignment.assignment.run.raw();
                    let attempt = assignment.assignment.attempt.raw();
                    let budget = observations::snapshot(store).tasks[&task].run_reserved;
                    peers.assignments.push((task, attempt));
                    let proof = store
                        .rows
                        .values()
                        .find_map(|record| match record {
                            root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))
                                if proof.task == task =>
                            {
                                Some(proof)
                            }
                            root::Record::Core(_)
                            | root::Record::Observability(_)
                            | root::Record::Infrastructure(_) => None,
                        })
                        .expect("durable assignment proof");
                    peers
                        .observer
                        .assigned(
                            clock.now,
                            jig_conformance::core::Assignment {
                                task,
                                attempt,
                                budget,
                                conversation: proof.conversation,
                                resumed: !assignment.turns.is_empty(),
                                settings: 1,
                            },
                            &[],
                        )
                        .map_err(finding)?;
                }
                let now = Time::from_nanos(clock.now);
                let outputs = peers.worker.deliver(now, channel, output);
                protocol::route(peers, now, outputs)
            }
            root::Output::Store(core::engine::store::Out::Switch) => {
                vec![Input::Event(store::switched())]
            }
            root::Output::Store(core::engine::store::Out::Load {
                load,
                range: core::engine::store::Range::Start { ranges, after },
            }) => {
                if ranges.as_ref() == core::RestoreRange::LIVE && after.is_none() {
                    peers.observed.push(r::Observed::RestartStage { position: 0 });
                }
                vec![Input::Event(store::start_page(&store.rows, load, &ranges, after.as_ref()))]
            }
            root::Output::ConnectorLoad(range) => {
                use jig_ops_domain_connectors::{Connector, number};
                let connector = match range {
                    root::Range::Infrastructure => Connector::Infrastructure,
                    root::Range::Observability => Connector::Observability,
                };
                peers.observed.push(r::Observed::RestartStage { position: u32::from(number(connector)) });
                store::connector_rows(&store.rows, &range).into_iter().map(Input::Event).collect()
            }
            root::Output::Infrastructure(call) => {
                if let Some(events) = scenarios::infrastructure(peers, &call) {
                    return Ok(events);
                }

                if peers.document_story
                    && let infra::SystemRequest::Apply { key, .. } = &call
                    && !documents::restarting(peers, key.task)
                {
                    // The external system may answer slowly. Let the client
                    // acknowledge the committed restarting panel first.
                    peers.pending_document_effects.push(call);
                    return Ok(Vec::new());
                }
                if let infra::SystemRequest::Apply { key, attempt, effect } = &call {
                    let attempt = *attempt;
                    let stable = observations::key(*key);
                    let (kind, resources, condition, target) = observations::parts(effect);
                    let delayed = peers.scenario.as_ref().is_some_and(|state| state.replaying);
                    if !delayed {
                        peers
                            .observed
                            .push(r::Observed::Released { requires: vec![r::Receipt::Outbox(2, stable, attempt)] });
                    }
                    let before = match effect {
                        infra::Effect::Restart { operation, .. } => {
                            vec![r::ValueObserved {
                                state: systems.production.find_restart(*operation).map(|_| *operation),
                                owner: None,
                            }]
                        }
                        infra::Effect::Scale { service, .. } => {
                            let name = production::ServiceName::new(
                                std::str::from_utf8(&service.environment).expect("fixture bytes"),
                                std::str::from_utf8(&service.name).expect("fixture bytes"),
                            );
                            vec![r::ValueObserved {
                                state: Some(u64::from(
                                    systems.production.read_service(&name).expect("fixture service").replicas,
                                )),
                                owner: None,
                            }]
                        }
                        infra::Effect::CreateEnvironment { environment, .. } => {
                            let pool = std::str::from_utf8(&environment.pool).expect("fixture pool");
                            let name = production::EnvironmentName::new(
                                pool,
                                std::str::from_utf8(&environment.name).expect("fixture environment"),
                            );
                            let before = systems.production.read_environment(&name);
                            peers.observed.push(r::Observed::Read {
                                resource: r::Name {
                                    connector: 2,
                                    path: infra::Resource::Pool(infra::Pool(environment.pool.clone()))
                                        .segments()
                                        .iter()
                                        .map(|v| v.to_vec())
                                        .collect(),
                                },
                                state: Some(u64::from(systems.production.used_slots(pool))),
                                at: clock.now,
                            });
                            vec![r::ValueObserved {
                                state: before.as_ref().map(|row| row.until),
                                owner: before.map(|row| {
                                    let origin = match row.key.origin {
                                        production::Purpose::Call { attempt, completion, position } => {
                                            r::EffectOrigin::Call { attempt, completion, position }
                                        }
                                        production::Purpose::Procedure { .. } => r::EffectOrigin::Procedure,
                                        production::Purpose::Projection { .. } => r::EffectOrigin::Projection,
                                    };
                                    r::EffectKey {
                                        deployment: row.key.deployment,
                                        task: row.key.task,
                                        purpose: row.key.purpose,
                                        origin,
                                    }
                                }),
                            }]
                        }
                        infra::Effect::TearDown { environment, .. } => {
                            let name = production::EnvironmentName::new(
                                std::str::from_utf8(&environment.pool).expect("fixture pool"),
                                std::str::from_utf8(&environment.name).expect("fixture environment"),
                            );
                            vec![r::ValueObserved {
                                state: systems.production.read_environment(&name).map(|_| 1),
                                owner: None,
                            }]
                        }
                        infra::Effect::Rollback { .. } => panic!("unused story effect"),
                    };
                    let previous = systems.production.observed().len();
                    let events = systems.infrastructure(call);
                    let applied = match &systems.production.observed()[previous] {
                        production::ObservedEffect::Restart { applied, .. }
                        | production::ObservedEffect::Scale { applied, .. }
                        | production::ObservedEffect::Create { applied, .. }
                        | production::ObservedEffect::TearDown { applied, .. } => *applied,
                        production::ObservedEffect::Silence { .. } | production::ObservedEffect::Rollback { .. } => {
                            panic!("unused story effect")
                        }
                    };
                    peers.observed.push(r::Observed::Effect {
                        connector: 2,
                        effect: r::EffectObserved {
                            kind,
                            key: stable,
                            resources,
                            condition,
                            target,
                            before,
                            applied,
                            copy: if delayed {
                                r::Copy::Late
                            } else if attempt == 1 {
                                r::Copy::First
                            } else {
                                r::Copy::Retried
                            },
                        },
                    });
                    return Ok(events.into_iter().map(infrastructure_input).collect());
                }
                systems.infrastructure(call).into_iter().map(infrastructure_input).collect()
            }
            root::Output::Observability(call) => systems
                .observability(call)
                .into_iter()
                .map(|event| {
                    observations::fact(&mut peers.observed, &event);
                    Input::Event(root::Event::Observability(obs::Event::System(event)))
                })
                .collect(),
            root::Output::Assemble(Assemble::Answer { to, key, part, .. }) => {
                if peers.scenario.is_some() {
                    return Ok(Vec::new());
                }
                vec![Input::Event(peers.protocol.answer(to, key, &part, true))]
            }
            root::Output::Assemble(Assemble::Read {
                to,
                key,
                kind: core::reads::RunReadKind::Settings,
                answer,
                ..
            }) => peers
                .protocol
                .settings_answer(to, key, &core::SettingsAnswer::from_read(*answer).expect("settings answer"))
                .into_iter()
                .map(Input::Event)
                .collect(),
            root::Output::Assemble(Assemble::Effect { to, key, part }) => {
                if let Some(state) = &mut peers.scenario {
                    state.answer(part);
                    return Ok(Vec::new());
                }
                vec![Input::Event(peers.protocol.answer(to, key, &part, false))]
            }
            root::Output::Assemble(Assemble::NoteBusy { to, key }) => vec![Input::Event(peers.protocol.busy(to, key))],
            root::Output::Assemble(Assemble::Refused { to, key, name: _, tool, admission }) => {
                vec![Input::Event(peers.protocol.refused(to, key, tool, admission.is_some()))]
            }
            root::Output::Account(accounts::Request::Component(request)) => {
                peers::account(request, Duration::from_secs(7200))
                    .into_iter()
                    .map(|event| Input::Event(root::Event::Engine(core::Event::Account(event))))
                    .collect()
            }
            root::Output::Party(core::engine::party::Out::Delivery { watcher, .. }) => {
                vec![Input::Event(root::Event::Party(core::engine::party::In::Delivered { watcher }))]
            }
            root::Output::Party(core::engine::party::Out::Reply { mut to, reply }) => {
                let token = std::mem::replace(&mut to, ReplyTo::new(Token::new(0))).into_token();
                if token.raw() == 100
                    && let people::Reply::SignedIn { person, sign_in, .. } = &reply
                {
                    peers.party.reply(100, jig_fake_parties::Reply::SignedIn { person: *person, sign_in: *sign_in });
                }
                peers.replies += 1;
                match reply {
                    people::Reply::SignedIn { sign_in: number, .. } => {
                        peers.sign_in = Some(number);
                    }
                    people::Reply::Outcome(_) => {}
                    other @ (people::Reply::Signer(_)
                    | people::Reply::Full { .. }
                    | people::Reply::SignedOut
                    | people::Reply::Refused(_)
                    | people::Reply::Again(_)) => {
                        panic!("unexpected party reply: {other:?}")
                    }
                }
                Vec::new()
            }
            root::Output::Party(core::engine::party::Out::Result { task, person, .. }) => {
                peers.results.push(task);
                let _ = person;
                Vec::new()
            }
            root::Output::Store(core::engine::store::Out::Load {
                load,
                range: core::engine::store::Range::Notes(_),
            }) => {
                let result = core::engine::store::Answer::Rows(core::engine::store::Rows::Records {
                    records: Box::new([]),
                    more: false,
                });
                vec![Input::Event(root::Event::Store(root::Store::Engine(core::engine::store::In::Loaded {
                    load,
                    result,
                })))]
            }
            root::Output::Store(core::engine::store::Out::Load {
                load,
                range: core::engine::store::Range::Window { task, from },
            }) => {
                use core::engine::store as port;
                let records = observations::core_store(store).rows;
                let result = match peers::transcript(&records, task, from) {
                    Ok(rows) => port::Answer::Rows(port::Rows::Turns {
                        turns: rows
                            .into_iter()
                            .map(|row| {
                                let bound = u32::try_from(row.transcript.len()).expect("stored turn bound");
                                let limits = jig_protocol_transcript::Limits::new(
                                    bound,
                                    jig_client_domain::contract::TurnLimits {
                                        messages: u32::MAX,
                                        blocks: u32::MAX,
                                        text: bound,
                                        outcome: bound,
                                    },
                                );
                                let text = jig_protocol_transcript::brief_text(&limits, &row.transcript).ok();
                                (row, text)
                            })
                            .collect(),
                        more: false,
                    }),
                    Err(failure) => port::Answer::Failed(failure),
                };
                vec![Input::Event(root::Event::Store(root::Store::Engine(port::In::Loaded { load, result })))]
            }
            root::Output::ApplicationDocument { watcher, document } => {
                documents::delivered(peers, store, document);
                vec![Input::Event(root::Event::Party(core::engine::party::In::Delivered { watcher }))]
            }
            root::Output::Party(
                core::engine::party::Out::ApplicationWatchEnded { watcher, .. }
                | core::engine::party::Out::WatchEnded { watcher, .. },
            ) => {
                peers.ended_documents.push(watcher.raw());
                Vec::new()
            }
            root::Output::IncidentAssociationRefused { .. } => panic!("owner association refused in conformance story"),
            root::Output::ApplicationRead { .. }
            | root::Output::Read { .. }
            | root::Output::Party(_)
            | root::Output::PartyNow(_)
            | root::Output::Account(_)
            | root::Output::Store(_)
            | root::Output::EngineApplication(_)
            | root::Output::ProjectMade { .. }
            | root::Output::Assemble(Assemble::Read { .. }) => Vec::new(),
            root::Output::Assemble(Assemble::LoadedNote { .. }) => {
                unreachable!("this root does not check loaded notes")
            }
            root::Output::Assemble(Assemble::CharterRoom { .. }) => {
                unreachable!("this root supplies no measured host-part costs")
            }
            root::Output::Assemble(
                Assemble::Claimed(_)
                | Assemble::Dropped { .. }
                | Assemble::ProofRestored { .. }
                | Assemble::ProofDropped { .. }
                | Assemble::CallRoomRefused { .. },
            ) => {
                unreachable!("assignments are assembled by the root")
            }
            root::Output::Commit { .. } | root::Output::Stop => unreachable!("harness consumed commit/stop"),
        })
    }
    fn poll(
        peers: &mut Peers,
        systems: &mut Systems,
        store: &mut Store,
        clock: Clock,
        ready: bool,
    ) -> Result<Vec<Input<root::Event>>, r::Violation> {
        let now = clock.now / 1_000_000_000;
        if now > systems.now {
            systems.production.advance(now - systems.now);
            systems.now = now;
        }
        let mut events = Vec::new();
        if ready && !peers.account_ready {
            peers.account_ready = true;
            if !store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ledger(tasks::Funder::Period {
                project: 1,
                period: 1,
            })))) {
                events.push(Input::Event(root::Event::Engine(core::Event::Application(
                    application_port::In::Period { project: 1, period: 1, budget: 1000, next: None },
                ))));
            }
            events.extend(
                peers::account(accounts::ToComponent::Want { account: 1 }, Duration::from_secs(7200))
                    .into_iter()
                    .map(|event| Input::Event(root::Event::Engine(core::Event::Account(event)))),
            );
        }
        if ready && let Some(up) = peers.party.tick(Time::from_nanos(clock.now)) {
            match up {
                jig_fake_parties::Up::SignIn { to, provider, subject } => {
                    events.push(Input::Event(root::Event::Party(core::engine::party::In::SignIn {
                        until: None,
                        held: None,
                        reply_to: ReplyTo::new(Token::new(to)),
                        identity: people::Identity {
                            key: people::IdentityKey { provider, subject },
                            login: b"oncall".as_slice().into(),
                            name: Box::new([]),
                        },
                    })));
                }
                jig_fake_parties::Up::Request { .. } => unreachable!("the on-call party scripts only authentication"),
            }
        }
        if ready {
            events.extend(funding::poll(peers, store));
        }
        if ready
            && peers.scenario.is_none()
            && let Some(sign_in) = peers.sign_in
        {
            for record in store.rows.values() {
                if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record
                    && let Some(proposal) = &row.proposal
                    && matches!(
                        proposal.state,
                        tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Person(1), .. }
                    )
                    && peers.asked_accept.insert((row.number, proposal.number))
                {
                    events.push(Input::Event(root::Event::Party(core::engine::party::In::Act {
                        act: Box::new(jig_domain_contract::ops::Act::one(
                            jig_domain_contract::ops::Actor::Party {
                                reply: ReplyTo::new(Token::new(200)),
                                sign_in,
                                key: {
                                    let mut key = [0; 16];
                                    key[..8].copy_from_slice(&row.number.to_be_bytes());
                                    key[8..].copy_from_slice(&proposal.number.to_be_bytes());
                                    key
                                },
                            },
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            jig_domain_contract::ops::Op::DecideProposal {
                                proposer: people::Proposer::Task(row.number),
                                proposal: proposal.number,
                                decision: people::ProposalDecision::Accept,
                                running: None,
                            },
                        )),
                        carrying: None,
                        models: Box::new([]),
                    })));
                }
            }
        }
        if ready && peers.document_story {
            events.extend(documents::poll(peers, store));
            let pending = std::mem::take(&mut peers.pending_document_effects);
            for call in pending {
                events.extend(Self::deliver(
                    peers,
                    systems,
                    store,
                    clock,
                    Delivery::Root(Box::new(root::Output::Infrastructure(call))),
                )?);
            }
        }
        events.extend(protocol::poll(peers, clock, ready)?);
        Ok(events)
    }
    fn submitted(peers: &mut Peers, store: &Store, _: Clock) -> Result<(), r::Violation> {
        let commit = store.pending.back().map(|pending| {
            jig_conformance::core::commit(pending.number, pending.writes.as_ref(), observations::core_write)
        });
        peers.observer.submitted(commit, Vec::new(), || observations::core_store(store)).map_err(finding)?;
        documents::leads_submitted(peers, store);
        if peers.document_story || peers.client_documents {
            documents::submitted(peers, store);
        }
        if peers.application_requests {
            peers.application_observed.extend(application::submitted(store));
        }
        Ok(())
    }
    fn observed(peers: &mut Peers, _: &Systems, store: &Store, clock: Clock) -> Result<Vec<r::Observed>, r::Violation> {
        observed_with(peers, store, clock, |_| {})
    }
    fn ready(domain: &root::Domain) -> bool {
        domain.ready()
    }
    fn quiescent(domain: &root::Domain) -> bool {
        domain.quiescent()
    }
    fn reclaim(domain: &mut root::Domain) {
        domain.reclaim();
    }
    fn maximum(_: &Config) -> u64 {
        OPS_HEAP_CEILING
    }
}

/// A reader's projection belongs to this inspection, never to a cached commit:
/// store completions can change rows without advancing `applied` (testing.md, 5).
/// The joint client observer consumes this same view at a new revision.
pub(crate) fn observed_with(
    peers: &mut Peers,
    store: &Store,
    clock: Clock,
    committed: impl FnOnce(&jig_conformance::core::Store<'_>),
) -> Result<Vec<r::Observed>, r::Violation> {
    let view = (store.applied != peers.observer.applied() || peers.applied != store.applied)
        .then(|| observations::core_store(store));
    if store.applied != peers.observer.applied() {
        peers.observer.durable(clock.now, view.as_ref().expect("new durable revision")).map_err(finding)?;
    }
    let mut observed = Vec::new();
    let mut answers = Vec::new();
    for evidence in std::mem::take(&mut peers.application_observed) {
        if matches!(evidence, r::Observed::ApplicationAnswered { .. }) {
            answers.push(evidence);
        } else {
            observed.push(evidence);
        }
    }
    observed.extend(peers.observer.take());
    observed.extend(answers);
    if peers.applied != store.applied {
        let view = view.as_ref().expect("new outside revision");
        committed(view);
        for row in store.rows.values() {
            if let root::Record::Core(core::Record::Core(core::CoreRecord::ProposalDecision(row))) = row
                && row.choice == people::ProposalChoice::Accepted
                && !peers.accepted.contains(&store.applied)
                && peers.accepted.is_empty()
            {
                peers.accepted.push(store.applied);
            }
        }
        for decision in &view.effects.decisions {
            if !peers.entries.iter().any(|(commit, kind)| *commit == store.applied && *kind == decision.kind) {
                peers.entries.push((store.applied, decision.kind));
            }
        }
        for row in store.rows.values() {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = row {
                for word in &row.inbox {
                    if let (tasks::MessageKind::Result(_), tasks::Party::Task(child)) = (&word.kind, word.from)
                        && peers.delivered_results.insert(child)
                    {
                        observed.push(r::Observed::Result { task: child, to: r::Source::Task(row.number) });
                    }
                }
            }
        }
        peers.applied = store.applied;
    }
    peers.pending_results.retain(|&(commit, task, parent)| {
        if commit > store.applied {
            return true;
        }
        if peers.delivered_results.insert(task) {
            observed.push(r::Observed::Result { task, to: r::Source::Task(parent) });
        }
        false
    });
    observed.append(&mut peers.observed);
    Ok(observed)
}

/// Native client facts share the independent submitted-row durability check.
pub(crate) fn client_document(peers: &mut Peers, store: &Store, document: &root::ClientDocument) {
    let retained = match document {
        root::ClientDocument::Observability(value) => matches!(value.as_ref(), obs::ClientDocument::Incident { .. }),
        root::ClientDocument::Infrastructure(value) => matches!(value.as_ref(), infra::ClientDocument::Panel { .. }),
    };
    if retained {
        documents::delivered(peers, store, document.clone());
    }
}

/// Play the night's recurring template without any agent assignment.
/// Returns the actual harness so the test can inspect outside evidence.
#[must_use]
pub fn night(seed: u64, cut: jig_conformance::Cut) -> jig_conformance::Harness<Ops> {
    let configuration = Config::new(seed, Story::Night);
    let retry = configuration.limits.infrastructure.retry_after_seconds * 1_000_000_000;
    let mut world = jig_conformance::Harness::<Ops>::new(configuration, seed);
    world.cut(cut);
    world.drain().expect("cold ops root");
    world.send(root::Event::Infrastructure(infra::Event::Names {
        project: 1,
        task: 1,
        resources: Box::new([infra::Resource::Service(infra::Service::new(
            b"staging".as_slice().into(),
            b"checkout".as_slice().into(),
        ))]),
    }));
    world.drain().expect("infrastructure resource names");
    world.advance(1800 * 1_000_000_000);
    world.drain().expect("thirty minutes of staging observations");
    let mut child_authority = config::task_authority(10);
    child_authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let mut standing = config::task_authority(30);
    standing.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Procedure(1)]), tasks: 1, depth: 1 };
    world.send(root::Event::Engine(core::Event::Application(application_port::In::StartRecurring {
        project: 1,
        authority: standing,
        template: tasks::RecurringTemplate {
            key: 1,
            overlap: tasks::RecurringOverlap::Skip,
            batch: Box::new([tasks::New {
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: jig_domain_tasks::Deadline::Named,
                label: 0,
                flags: jig_domain_tasks::Flags::PLAIN,
                number: 1,
                project: 1,
                executor: tasks::Executor::Procedure { connector: 2, code: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"night scale staging".as_slice().into(),
                    parameters: Box::new([
                        tasks::Parameter::Bytes { name: 1, value: b"staging".as_slice().into() },
                        tasks::Parameter::Bytes { name: 2, value: b"checkout".as_slice().into() },
                        tasks::Parameter::Number { name: 3, value: 1 },
                        tasks::Parameter::Number { name: 4, value: 7200 },
                    ]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                authority: child_authority,
                numbers: tasks::Numbers { budget: 10, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: 1, period: 0 },
                dependencies: Box::new([]),
                holdings: Box::new([tasks::Holding::Write {
                    resource: tasks::Name {
                        connector: 2,
                        path: infra::Resource::Service(infra::Service::new(
                            b"staging".as_slice().into(),
                            b"checkout".as_slice().into(),
                        ))
                        .segments(),
                    },
                    kind: 1,
                    idle_bound: None,
                }]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
    })));
    world.drain().unwrap_or_else(|error| panic!("night: {error:?}\n{}", world.trace.join("\n")));
    // A crash after the sent entry may leave a conditional write uncertain.
    // Advance its configured retry bound so lookup and settlement can finish.
    world.advance(retry);
    world.drain().unwrap_or_else(|error| panic!("night retry: {error:?}\n{}", world.trace.join("\n")));
    world
}

/// The alert storm and incident, including the person's authenticated decision.
#[must_use]
pub fn alert(seed: u64, cut: jig_conformance::Cut) -> jig_conformance::Harness<Ops> {
    alert_documents(seed, cut, false)
}

/// Observe paced whole application documents during the real alert story.
#[must_use]
pub fn documents(seed: u64) -> jig_conformance::Harness<Ops> {
    alert_documents(seed, jig_conformance::Cut::None, true)
}

fn alert_documents(seed: u64, cut: jig_conformance::Cut, documents: bool) -> jig_conformance::Harness<Ops> {
    let mut configuration = Config::new(seed, Story::Alert);
    configuration.documents = documents;
    let retry = configuration.limits.infrastructure.retry_after_seconds * 1_000_000_000;
    let ask = config::chat_from(&configuration.configuration, &configuration.limits, b"@watch_setup");
    let mut world = jig_conformance::Harness::<Ops>::new(configuration, seed);
    world.cut(cut);
    world.drain().expect("cold ops root");
    world.send(root::Event::Infrastructure(infra::Event::Names {
        project: 1,
        task: 1,
        resources: Box::new([infra::Resource::Service(infra::Service::new(
            b"production".as_slice().into(),
            b"checkout".as_slice().into(),
        ))]),
    }));
    world.send(root::Event::Party(core::engine::party::In::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(101)),
                    sign_in: world.peers.sign_in.expect("on-call session"),
                    key: [2; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
    }));
    world.drain().unwrap_or_else(|error| panic!("watch: {error:?}\n{}", world.trace.join("\n")));
    for number in [7, 8, 9] {
        world.send(root::Event::Observability(obs::Event::System(obs::SystemEvent::Alert {
            own: false,
            alert: obs::Alert {
                number,
                service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
                severity: 1,
            },
        })));
    }
    world.drain().unwrap_or_else(|error| panic!("storm: {error:?}\n{}", world.trace.join("\n")));
    world.systems.production.inject_incident(&production::ServiceName::new("production", "checkout"));
    world.send(root::Event::Observability(obs::Event::System(obs::SystemEvent::Alert {
        own: false,
        alert: obs::Alert {
            number: 12,
            service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
            severity: 3,
        },
    })));
    world.advance(1_000_000_000);
    world.drain().unwrap_or_else(|error| panic!("incident: {error:?}\n{}", world.trace.join("\n")));
    world.advance(retry);
    world.drain().unwrap_or_else(|error| panic!("recovery: {error:?}\n{}", world.trace.join("\n")));
    world.advance(retry);
    world.drain().expect("settle an uncertain restart after its retry deadline");
    // A cut around lead creation can defer I or T2 to the next retry clock.
    // Two bounded fact/recovery windows cover that resumed run and its effect.
    for _ in 0..2 {
        refresh_alert_facts(&mut world);
        world.drain().expect("restart after recovered triage or lead");
        world.advance(10_000_000_000);
        world.drain().expect("production recovery clock");
    }
    let refreshed = world.systems.infrastructure(infra::SystemRequest::Service {
        service: infra::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
    });
    for event in refreshed {
        world.send(root::Event::Infrastructure(infra::Event::System(event)));
    }
    world.drain().unwrap_or_else(|error| panic!("result: {error:?}\n{}", world.trace.join("\n")));
    world.advance(1_000_000_000);
    world.drain().expect("read the result");
    if documents {
        let refreshed = world.systems.observability(obs::SystemRequest::Facts {
            service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
        });
        for event in refreshed {
            world.send(root::Event::Observability(obs::Event::System(event)));
        }
        world.drain().expect("incident health after remediation");
    }
    read_report(&mut world, cut);
    world
}

fn refresh_alert_facts(world: &mut jig_conformance::Harness<Ops>) {
    let refreshed = world.systems.infrastructure(infra::SystemRequest::Service {
        service: infra::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
    });
    for event in refreshed {
        world.send(root::Event::Infrastructure(infra::Event::System(event)));
    }
    let refreshed = world.systems.observability(obs::SystemRequest::Facts {
        service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
    });
    for event in refreshed {
        observations::fact(&mut world.peers.observed, &event);
        world.send(root::Event::Observability(obs::Event::System(event)));
    }
}

fn read_report(world: &mut jig_conformance::Harness<Ops>, cut: jig_conformance::Cut) {
    // The scripted client reads the committed archive under this fixture's
    // authenticated project-owner permission, without copying a live result.
    let sign_in = world.peers.sign_in.expect("on-call session");
    let row = world
        .store
        .rows
        .get(&root::Key::Core(core::Key::People(people::Key::SignIn(sign_in))))
        .expect("durable sign-in");
    let root::Record::Core(core::Record::People(people::Stored::SignIn { person, expires, .. })) = row else {
        panic!("sign-in row");
    };
    assert_eq!(*person, 1);
    assert!(expires.as_nanos() > world.clock().now);
    let role = world.store.rows.get(&root::Key::Core(core::Key::People(people::Key::Roles(1)))).expect("project roles");
    let root::Record::Core(core::Record::People(people::Stored::Roles { holdings, .. })) = role else {
        panic!("roles row");
    };
    assert!(holdings.iter().any(|holding| holding.person == *person && holding.role == people::Role::Owner));
    let result = world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(5)))).unwrap_or_else(|| {
        panic!(
            "incident report missing {cut:?}: {:?}\n{}",
            world
                .store
                .rows
                .values()
                .filter_map(|row| match row {
                    root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) if task.number == 5 =>
                        Some((task.phase.clone(), task.inbox.clone(), task.numbers)),
                    root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => None,
                })
                .collect::<Vec<_>>(),
            world.trace.join("\n")
        )
    });
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(task))) = result else {
        panic!("ended task row");
    };
    assert_eq!(task.project, 1);
    assert!(
        matches!(&task.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words })) if words.as_ref() == b"checkout recovered after the accepted restart")
    );
    world.peers.results.push(task.number);
}

impl Peers {
    #[must_use]
    pub fn has_active_agent(&self) -> bool {
        self.agents.active()
    }
}

mod funding;

// Recording observers check durable rows and release fences before the harness referee.
fn finding(why: String) -> r::Violation {
    r::Violation { promise: r::Promise::Commit, why }
}
