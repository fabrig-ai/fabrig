//! The testing application adapter (`domain/testing.md`, 5). Its peers report
//! outside observations; the conformance harness owns the engine and store.
#![forbid(unsafe_code)]
use core::engine::store as engine_store;
use jig_conformance::scenarios::Scenario;
use jig_conformance::{
    Application, Clock, Input, Output,
    core::peers,
    referee::{Promise, Violation},
};
use jig_core_kit::Store;
use jig_core_kit::conformance::Observer;
use jig_core_kit::peers::{ENGINE_CHANNEL, Peers, own_worker};
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Assemble;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_parties::{Act, Ask, Party, Role};
use jig_fake_workers::{Script, Worker};
use jig_test_connector as connector;
use jig_test_domain as root;
use jig_test_system::System;
use skein_lib::{Duration, Env, Queue, Time, Wall};
mod store;
use jig_test_store::{StoreOut, Up};

/// Tiny limits and seeded vocabulary, reconstructed on every cold start.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub seed: u64,
    pub engine: bool,
    pub workers: u32,
    pub scenario: Option<Scenario>,
    limits: root::Limits,
    fault: negative::Fault,
    deletion: bool,
}

impl Config {
    /// Construct seeded vocabulary and retain its limits for each iteration.
    #[must_use]
    pub fn new(seed: u64, engine: bool, workers: u32, scenario: Option<Scenario>) -> Self {
        let mut config = Self {
            seed,
            engine,
            workers,
            scenario,
            // root() below derives the exact scenario limits. Its input does
            // not use this field, so constructing a second fixture adds nothing.
            limits: jig_test_profile::limits(),
            fault: negative::Fault::None,
            deletion: false,
        };
        config.limits = config.root().1;
        config
    }

    /// Choose one deliberate boundary corruption for a referee sensitivity story.
    #[must_use]
    pub fn broken(mut self, fault: negative::Fault) -> Self {
        self.fault = fault;
        self
    }

    /// Grant the testing connector the deployment's project removal act.
    #[must_use]
    pub fn deleting(mut self) -> Self {
        self.deletion = true;
        self.limits = self.root().1;
        self
    }

    fn engine_worker(self) -> Option<u32> {
        self.engine.then_some(1)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one conformance fixture applies each scenario's limits and default worker settings before making its root"
    )]
    fn root(self) -> (root::Config, root::Limits) {
        let (mut config, mut limits) = jig_core_kit::peers::fixture(self.seed, u32::from(self.engine));
        config.core.defaults.workers = (0..self.workers)
            .map(|index| jig_domain_core::settings::WorkerSetting {
                number: index.checked_add(1 + u32::from(self.engine)).expect("fixture worker number"),
                name: format!("worker-{index}").into_bytes().into_boxed_slice(),
                places: 1,
                digest: Some([7; 32]),
                withdrawn: false,
            })
            .collect();
        if let Some(number) = self.engine_worker() {
            own_worker(&mut config, number);
        }
        if self.scenario == Some(Scenario::Compound) {
            limits.engine.tasks.tasks = 3;
            limits.engine.tasks.project_tasks = 3;
            limits.engine.tasks.tree_tasks = 3;
            limits.engine.tasks.inbox_messages = 5;
            limits.engine.tasks.inbox_bytes = 512;
            limits.engine.people.inbox_recipients = 24;
            limits.engine.tasks.batch = 2;
            limits.engine.authority.batch = 2;
            let mut domain = authority::Domain::new(config.core.defaults.rules.clone(), limits.engine.authority)
                .expect("compound authority bounds");
            let policy = config.core.seed_projects[0].policy.policy.clone();
            let mut out = Queue::uncapped();
            authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
            assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
            config.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
            config.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
                .expect("checked rules"))
            .rules()
            .clone();
            limits.engine.fleet.slots = 3;
            limits.engine.people.operations = 3;
        }
        if self.scenario == Some(Scenario::ShrinkingPool) {
            limits.engine.fleet.slots = 3;
            limits.engine.tasks.inbox_bytes = 512;
            limits.engine.tasks.inbox_messages = 5;
            limits.engine.people.inbox_recipients = 24;
            jig_test_profile::edit_role(&mut config.core, |role| role.authority.budget.spend = 80);
        }
        if matches!(self.scenario, Some(Scenario::ConversationEndsWhileRead | Scenario::QueryWatchedWhileTasksEnd)) {
            limits.engine.fleet.slots = 3;
        }
        if self.scenario == Some(Scenario::QueryWatchedWhileTasksEnd) {
            limits.engine.people.operations = 3;
            limits.engine.tasks.tasks = 3;
            limits.engine.tasks.project_tasks = 3;
        }
        if self.scenario == Some(Scenario::StandingTask) {
            limits.engine.tasks.tasks = 5;
            limits.engine.tasks.project_tasks = 5;
        }
        if self.scenario == Some(Scenario::OtherHand) {
            for kind in &mut config.first.kinds {
                if kind.kind == 5 {
                    kind.recovery = connector::Recovery::Conditional;
                }
            }
        }
        if matches!(self.scenario, Some(Scenario::ChangedJudge | Scenario::NarrowingPolicy)) {
            let rules = config.core.defaults.rules.clone();
            let mut policy = config.core.seed_projects[0].policy.policy.clone();
            policy.requirements = Box::new([authority::Requirement {
                connector: 1,
                kind: 5,
                pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Open(Box::new([])) },
                judge: authority::Judge { connector: 2, requirement: 9, parameters: 0 },
                guard: authority::Guard::Observed { freshness: Duration::from_secs(60) },
                must_be_guarded: false,
            }]);
            let mut checked = authority::Domain::new(rules, limits.engine.authority).expect("scenario authority fits");
            let mut out = Queue::uncapped();
            authority::step(&mut checked, authority::Event::Policy { project: 1, policy }, &mut out);
            assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
            config.core.seed_projects[0].policy.policy = checked.policy(1).expect("checked seed policy").clone();
            config.core.defaults.rules =
                (jig_domain_authority::Domain::new(checked.rules().clone(), *checked.limits()).expect("checked rules"))
                    .rules()
                    .clone();
        }
        if self.deletion {
            limits.engine.tasks.tasks = 5;
            limits.engine.tasks.project_tasks = 5;
            limits.engine.tasks.tree_tasks = 5;
            limits.engine.tasks.batch = 2;
            limits.engine.authority.batch = 2;
            limits.engine.people.operations = 4;
            limits.engine.fleet.slots = 3;
            limits.engine.tasks.inbox_messages = 5;
            limits.engine.tasks.inbox_bytes = 512;
            limits.engine.people.inbox_recipients = 24;
            config.core.defaults.rules.ceiling.notes = authority::Scopes::PROJECT;
            config.core.seed_projects[0].policy.policy.ceiling.notes = authority::Scopes::PROJECT;
            for role in &mut config.core.seed_projects[0].policy.policy.roles {
                role.authority.notes = authority::Scopes::PROJECT;
            }
            config.core.grants = Box::new([people::ActGrant {
                connector: 1,
                may: Box::new([people::ActKind::RemoveProject, people::ActKind::Adopt]),
            }]);
        }
        jig_core_kit::peers::journal(&mut limits);
        (config, limits)
    }
}

// The most held of this world's stories, all binaries counting:
// 1,200,873 bytes with standing sessions and talks, in
// fuzzy::snapshot::standing_task_every_snapshot_matches_complete_fresh_state (seed 87).
// A ceiling, a quarter above, rounded up to two significant digits
// (skein's testing-strategy.md, 6); it moves by hand only in the commit
// of a real change that passes it, never on a type's size.
const CONFORMANCE_HEAP_CEILING: u64 = 1_600_000;
const CALLER_KEY: [u8; 16] = [1; 16];

/// The testing engine; the trait is implemented only in ordinary world code.
#[derive(Debug)]
pub struct Testing;

/// A released root output, including immediate observations and cold loads.
#[derive(Debug)]
pub enum Delivery {
    /// A journal-held output.
    Held(root::Delivery),
    /// A root observation that decides nothing.
    Assemble(Assemble),
    Account(accounts::Request),
    Staged(jig_domain_contract::requests::Ask),
    /// A connector retains this event until a later engine can take it.
    Busy(Box<root::Event>),
    /// The first request of a start walk (or switch), with its observed phase.
    Start {
        phase: core::start::Phase,
        out: StoreOut,
    },
}

/// The outside correlation state of the application's scripted peers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Neighbours {
    pub peers: Peers,
    engine_worker: Option<u32>,
    observer: Observer,
    account_ready: bool,
    pub assignments: Vec<(u64, u64)>,
    pub answers: u64,
    pub acts: Vec<people::Outcome>,
    pub drained: Vec<u64>,
    pub busy_events: Vec<String>,
    pub start_phases: Vec<core::start::Phase>,
    pub calls: Vec<core::CallPart>,
    pub hold_writes: bool,
    pub pending_writes: Vec<(u16, connector::SystemRequest)>,
    pub pending_asks: Vec<(u8, jig_domain_people::PartyIntent)>,
    pub next_fault: jig_test_system::Fault,
    pub scenario: Option<Scenario>,
    pub children: Vec<u64>,
    pub initial_assignments: usize,
    pub pending_proposal: Option<u64>,
    pub saved_deadline: Option<Wall>,
    fault: negative::Fault,
    routes: Vec<jig_conformance::referee::Observed>,
    query: scenarios::queries::State,
    lifecycle: scenarios::lifecycle::State,
}

fn env(config: &Config, clock: Clock) -> Env<root::Limits> {
    Env { now: Time::from_nanos(clock.now), wall: Wall::from_nanos(clock.now), limits: config.limits }
}

impl Neighbours {
    fn cold_receipts(store: &Store, receipts: &mut std::collections::BTreeSet<jig_conformance::referee::Receipt>) {
        use jig_conformance::referee::Receipt;
        for row in store.rows.values() {
            match row {
                root::Record::Core(core::Record::People(people::Stored::SignIn { number, .. })) => {
                    receipts.insert(Receipt::SignIn(*number));
                }
                root::Record::Core(core::Record::People(people::Stored::Answer { key, .. })) => {
                    receipts.insert(Receipt::Party(key.person, key.key));
                }
                root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task))) => {
                    receipts.extend(task.inbox.iter().map(|word| Receipt::Word(task.number, word.number)));
                    if let tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), entry, .. } =
                        task.escalation
                    {
                        receipts.insert(Receipt::Word(holder, entry));
                    }
                }
                root::Record::Connector { number, record: connector::Record::Outbox(row) } => {
                    if let Some(attempt) = row.attempt {
                        receipts.insert(Receipt::Outbox(
                            *number,
                            jig_core_kit::conformance::effect_key(row.key),
                            attempt.number,
                        ));
                    }
                }
                root::Record::Core(_) | root::Record::Connector { .. } => {}
            }
        }
    }
}

/// Lower-domain fixture rows are restored only on the first empty-store load,
/// then travel in its first real journal commit and every subsequent cold load.
pub struct Engine {
    root: root::Domain,
    fixture: Option<Box<[root::Record]>>,
    journal: Box<[root::Record]>,
}
impl std::ops::Deref for Engine {
    type Target = root::Domain;
    fn deref(&self) -> &Self::Target {
        &self.root
    }
}
impl std::ops::DerefMut for Engine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.root
    }
}

/// Configuration-derived settings for each fresh set of neighbours.
pub struct PeerSetup {
    observer: Observer,
    creating: jig_test_profile::fixtures::Creating,
    script: Box<[Script]>,
}

impl Application for Testing {
    type Domain = Engine;
    type Store = Store;
    type Config = Config;
    type PeerSetup = PeerSetup;
    type Systems = [System; 2];
    type Peers = Neighbours;
    type Event = root::Event;
    type Delivery = Delivery;

    fn build(config: &Config) -> Engine {
        let (mut configuration, limits) = config.root();
        configuration.resource_kinds[0] = jig_test_profile::resource_kinds();
        let fixture = jig_test_profile::fixtures::account_rows(&configuration.core.settings.llm_providers);
        let domain = root::Domain::new(configuration, &limits);
        Engine { root: domain, fixture: Some(fixture), journal: Box::new([]) }
    }

    fn rehearse(domain: &mut Engine) {
        domain.root.rehearse();
    }

    fn rehearsed(domain: &Engine) -> bool {
        domain.root.rehearsed()
    }

    fn refused(domain: &Engine) -> Option<String> {
        domain
            .root
            .start_failure()
            .map(|(_, failure)| format!("{failure:?}"))
            .or_else(|| domain.root.start_page_failure().map(|(_, failure)| format!("{failure:?}")))
    }

    fn start_phase(domain: &Engine) -> String {
        format!("{:?}", domain.root.start_phase())
    }

    fn systems(config: &Config, _: u64) -> [System; 2] {
        let mut systems = [System::new(), System::new()];
        if matches!(config.scenario, Some(Scenario::ChangedJudge | Scenario::NarrowingPolicy)) {
            systems[1].other_hand(&jig_test_connector_kit::path(1, 1), 13);
        }
        systems
    }

    fn bootstrap(config: &Config) -> (Store, PeerSetup) {
        let script = match config.scenario {
            Some(Scenario::QueryWatchedWhileTasksEnd) => {
                Box::new([Script::Wait, Script::Finish { report: b"query task done".as_slice().into() }])
                    as Box<[Script]>
            }
            Some(Scenario::ConversationEndsWhileRead) => Box::new([
                Script::Wait,
                Script::Turn { body: b"conversation turn".as_slice().into(), cost: 1, read: None },
                Script::Wait,
                Script::Finish { report: b"conversation done".as_slice().into() },
            ]) as Box<[Script]>,
            Some(Scenario::Compound) => Box::new([Script::Wait, Script::Wait]) as Box<[Script]>,
            Some(Scenario::Grace) => {
                Box::new([Script::Wait, Script::Wait, Script::Finish { report: b"grace finished".as_slice().into() }])
                    as Box<[Script]>
            }
            Some(Scenario::ShrinkingPool) => {
                Box::new([Script::Wait, Script::Finish { report: b"pool done".as_slice().into() }]) as Box<[Script]>
            }
            Some(Scenario::StandingTask) => {
                Box::new([Script::Wait, Script::Finish { report: b"period done".as_slice().into() }]) as Box<[Script]>
            }
            Some(Scenario::RunBudget) => run_budget_script(),
            None
            | Some(
                Scenario::LateCopy
                | Scenario::OtherHand
                | Scenario::UncertainRestarts
                | Scenario::ChangedJudge
                | Scenario::NarrowingPolicy
                | Scenario::RacingDecisions,
            ) => Box::new([
                Script::Wait,
                Script::Turn { body: b"whole turn".as_slice().into(), cost: 2, read: None },
                Script::Park,
            ]),
        };
        let (configuration, limits) = config.root();
        let mut observer = Observer::recording(&configuration);
        if config.scenario == Some(Scenario::OtherHand) {
            observer
                .referee
                .policy
                .participating
                .insert(jig_conformance::referee::Name { connector: 1, path: vec![vec![1], vec![1]] });
        }
        let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
        let store = Store::starting(&config.limits, &configuration.core.settings.models);
        (store, PeerSetup { observer, creating, script })
    }

    fn open_rehearsal(_: &mut Store, _: u64) -> Result<(), String> {
        // The memory fork is already cold-opened with no in-flight work.
        Ok(())
    }

    fn peers(config: &Config, _: u64, setup: &PeerSetup) -> Neighbours {
        let worker = |number| Worker::new(number, 1, (0..8).map(|_| setup.script.clone()).collect());
        let mut workers: Vec<_> = (0..config.workers).map(|index| worker(7 + u64::from(index))).collect();
        if config.engine {
            workers.insert(0, worker(ENGINE_CHANNEL));
        }
        let mut peers = Peers::new(
            workers,
            vec![Party::new(
                1,
                Role::Owner,
                10_000,
                Box::new([
                    Act::SignIn { provider: 0, subject: 7_u64.to_be_bytes().into() },
                    Act::Request { key: CALLER_KEY, ask: Ask::Chat { words: b"work".as_slice().into() } },
                ]),
            )],
        );
        peers.creating = Some(setup.creating.clone());
        Neighbours {
            peers,
            engine_worker: config.engine_worker(),
            observer: setup.observer.clone(),
            account_ready: false,
            assignments: Vec::new(),
            answers: 0,
            acts: Vec::new(),
            drained: Vec::new(),
            busy_events: Vec::new(),
            start_phases: Vec::new(),
            calls: Vec::new(),
            hold_writes: false,
            pending_writes: Vec::new(),
            pending_asks: Vec::new(),
            next_fault: jig_test_system::Fault::None,
            scenario: config.scenario,
            children: Vec::new(),
            initial_assignments: 0,
            pending_proposal: None,
            saved_deadline: None,
            fault: config.fault,
            routes: Vec::new(),
            query: scenarios::queries::State::default(),
            lifecycle: scenarios::lifecycle::State::new(config.seed),
        }
    }

    fn policy(peers: &Neighbours) -> &jig_conformance::referee::Policy {
        &peers.observer.referee.policy
    }

    fn start(_: &Config, store: &mut Store) -> Vec<root::Event> {
        vec![root::Event::StartBegin { pending: store.generation_pending }]
    }

    fn cold(peers: &mut Neighbours, store: &Store, clock: Clock) -> Result<(), Violation> {
        peers.observer.cold(clock.now, store).map_err(finding)?;
        peers.peers.restart(peers.engine_worker);
        peers.account_ready = false;
        peers.pending_writes.clear();
        Ok(())
    }

    fn timers(_: &Config) -> Vec<root::Event> {
        vec![
            root::Event::Timer(core::Timer::Fleet),
            root::Event::Timer(core::Timer::Tasks),
            root::Event::Timer(core::Timer::People),
            root::Event::Timer(core::Timer::Answers),
            root::Event::ConnectorTimer { number: 1 },
            root::Event::ConnectorTimer { number: 2 },
        ]
    }

    fn step(domain: &mut Engine, config: &Config, clock: Clock, input: Input<root::Event>) {
        let env = env(config, clock);
        let mut input = negative::input(domain, config, clock, input);
        if domain.start_phase() == Some(core::start::Phase::LoadCore)
            && let Input::Event(root::Event::Store(engine_store::In::Loaded {
                result: engine_store::Answer::Rows(engine_store::Rows::Start { items, next }),
                ..
            })) = &mut input
        {
            if items.iter().any(|item| {
                matches!(item, engine_store::Item::Record(core::Record::Core(core::CoreRecord::Deployment(_))))
            }) {
                domain.fixture = None;
            }
            if next.is_none()
                && let Some(rows) = domain.fixture.take()
            {
                // The empty-store fixture is not durable until the seed's first commit.
                let mut page = std::mem::take(items).into_vec();
                page.extend(rows.iter().map(|row| match row {
                    root::Record::Core(row) => engine_store::Item::Record(row.clone()),
                    root::Record::Connector { .. } => unreachable!("accounts fixture belongs to the core"),
                }));
                *items = page.into_boxed_slice();
                domain.journal = rows;
            }
        }
        match input {
            Input::Event(event) => root::step(domain, &env, event),
            Input::Committed(number) => root::step(domain, &env, root::Event::Committed { number, fill: 0 }),
            Input::Failed(number) => root::step(domain, &env, root::Event::Failed { number }),
        }
    }

    fn release(domain: &mut Engine, config: &Config, clock: Clock) -> Vec<Output<root::Write, Delivery>> {
        let mut queue = Queue::with_capacity(128);
        root::release(domain, &env(config, clock), &mut queue);
        let mut outputs = Vec::new();
        while let Some(request) = queue.pop() {
            outputs.push(match request {
                root::Request::Workers(_)
                | root::Request::StoreCatalogue { .. }
                | root::Request::ClientsCatalogue { .. }
                | root::Request::Party(_)
                | root::Request::ApplicationNow(_) => continue,
                root::Request::Commit { number, mut writes } => {
                    let mut rows = Vec::new();
                    while let Some(write) = writes.pop() {
                        rows.push(write);
                    }
                    rows.extend(std::mem::take(&mut domain.journal).into_vec().into_iter().map(root::Write::Save));
                    Output::Commit { number, writes: rows.into_boxed_slice() }
                }
                root::Request::Deliver(root::Delivery::Store(
                    out @ (engine_store::Out::Switch
                    | engine_store::Out::Load { range: engine_store::Range::Start { after: None, .. }, .. }),
                )) => Output::Deliver(Delivery::Start {
                    phase: domain.start_phase().expect("engine reported phase"),
                    out: StoreOut::Engine(out),
                }),
                root::Request::Deliver(root::Delivery::ConnectorLoad { number, after: None }) => {
                    Output::Deliver(Delivery::Start {
                        phase: domain.start_phase().expect("engine reported connector restore"),
                        out: StoreOut::ConnectorLoad { number, after: None },
                    })
                }

                root::Request::Deliver(delivery) => Output::Deliver(Delivery::Held(delivery)),

                root::Request::Staged(ask) => Output::Deliver(Delivery::Staged(ask)),
                root::Request::Assemble(value) => Output::Deliver(Delivery::Assemble(value)),
                root::Request::Account(request) => Output::Deliver(Delivery::Account(request)),
                root::Request::Busy { event } => Output::Deliver(Delivery::Busy(event)),
                root::Request::Stop => Output::Stop,
            });
        }
        negative::released(domain, config, clock, outputs)
    }

    fn inbound(peers: &mut Neighbours, store: &Store, clock: Clock, event: &mut root::Event) -> Result<(), Violation> {
        if !matches!(
            event,
            root::Event::StartBegin { .. }
                | root::Event::Engine(
                    core::Event::Store(_)
                        | core::Event::Connector(..)
                        | core::Event::Host(..)
                        | core::Event::Hosting(
                            core::engine::host::Hosting::Assembled(_)
                                | core::engine::host::Hosting::Answered { .. }
                                | core::engine::host::Hosting::Rendered { .. }
                                | core::engine::host::Hosting::Asked { .. }
                                | core::engine::host::Hosting::Read { .. }
                                | core::engine::host::Hosting::Decided { .. }
                                | core::engine::host::Hosting::Subscribe { .. }
                        )
                        | core::Event::Resume(_)
                )
                | root::Event::ConnectorPage { .. }
                | root::Event::Store(
                    engine_store::In::Loaded {
                        result: engine_store::Answer::Rows(engine_store::Rows::Start { .. }),
                        ..
                    } | engine_store::In::Switched
                        | engine_store::In::Census(_)
                )
                | root::Event::StartPageRefused { .. }
        ) {
            peers.observer.inbound(store, clock.now, event).map_err(finding)?;
        }
        Ok(())
    }

    #[expect(clippy::too_many_lines, reason = "the root delivery vocabulary has one exhaustive outside translation")]
    fn deliver(
        peers: &mut Neighbours,
        systems: &mut [System; 2],
        store: &mut Store,
        clock: Clock,
        delivery: Delivery,
    ) -> Result<Vec<Input<root::Event>>, Violation> {
        let delivery = negative::delivery(peers.fault, delivery);
        let Delivery::Held(mut delivery) = delivery else {
            return Ok(match delivery {
                Delivery::Staged(ask) => peers.peers.take_up(ask).into_iter().map(Input::Event).collect(),
                Delivery::Assemble(Assemble::Read {
                    to,
                    key,
                    kind: core::reads::RunReadKind::Settings,
                    answer,
                    ..
                }) => peers
                    .peers
                    .protocol
                    .settings_answer(
                        to.into_token(),
                        key,
                        &core::SettingsAnswer::from_read(*answer).expect("settings answer"),
                    )
                    .into_iter()
                    .map(Input::Event)
                    .collect(),
                Delivery::Assemble(Assemble::Effect { to, key, part }) => peers
                    .peers
                    .protocol
                    .answer(to.into_token(), key, &part, false)
                    .into_iter()
                    .map(Input::Event)
                    .collect(),
                Delivery::Account(accounts::Request::Component(request)) => {
                    peers::account(request, Duration::from_secs(60))
                        .into_iter()
                        .map(|event| Input::Event(root::Event::Engine(core::Event::Account(event))))
                        .collect()
                }
                Delivery::Start { phase, out } => {
                    peers.start(store, phase, out);
                    Vec::new()
                }
                Delivery::Busy(event) => {
                    peers.busy_events.push(format!("{event:?}"));
                    Vec::new()
                }
                Delivery::Assemble(_)
                | Delivery::Account(accounts::Request::Signing(_) | accounts::Request::Closed) => Vec::new(),
                Delivery::Account(_) => unreachable!("the accounts port sends only component requests"),
                Delivery::Held(_) => unreachable!("held handled above"),
            });
        };
        scenarios::queries::delivered(peers, store, &delivery);
        scenarios::lifecycle::delivered(peers, &delivery);
        peers.observer.delivered(clock.now, &mut delivery).map_err(finding)?;
        peers.peers.delivered(&delivery);
        Ok(match delivery {
            root::Delivery::Projection { connector, feed } => {
                if feed.closing {
                    vec![Input::Event(root::Event::connector_up(
                        connector,
                        jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
                    ))]
                } else {
                    Vec::new()
                }
            }

            root::Delivery::EngineApplication(application::Out::Drained) => {
                peers.drained.push(store.applied);
                peers.routes.push(jig_conformance::referee::Observed::Drained { at: store.applied });
                Vec::new()
            }
            root::Delivery::Assigned { assignment, .. } => {
                peers.assignments.push((assignment.task, assignment.attempt));
                Vec::new()
            }
            root::Delivery::EngineApplication(application::Out::Acted { outcome, .. }) => {
                peers.acts.push(outcome);
                Vec::new()
            }
            root::Delivery::Party(core::engine::party::Out::Reply { to, reply }) => {
                peers.answers += 1;
                peers.peers.reply(to, &reply);
                Vec::new()
            }
            root::Delivery::System { connector: number, call } => {
                if peers.fault == negative::Fault::RepeatedEffect {
                    negative::repeat(&mut systems[usize::from(number - 1)], &call);
                }
                let mut fault = jig_test_system::Fault::None;
                if matches!(call, connector::SystemRequest::Apply { .. }) {
                    if peers.hold_writes {
                        peers.pending_writes.push((number, call));
                        return Ok(Vec::new());
                    }
                    fault = peers.next_fault;
                    peers.next_fault = jig_test_system::Fault::None;
                }
                let event = systems[usize::from(number - 1)].answer(call, fault);
                vec![Input::Event(root::Event::Connector { number, event: connector::Event::System(event) })]
            }
            root::Delivery::LostRead { connector, resource, call, .. } => vec![Input::Event(root::Event::WriterRead {
                connector,
                resource,
                event: systems[usize::from(connector - 1)].answer(call, jig_test_system::Fault::None),
            })],
            root::Delivery::Procedure { connector: number, code, context, .. } => {
                vec![Input::Event(root::Event::Connector {
                    number,
                    event: root::procedure_input(&context, code, jig_test_connector_kit::path(1, 1)),
                })]
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Sources { sources } } => {
                assert!(sources.is_empty(), "conformance worker source fixture");
                vec![Input::Event(root::Event::Link {
                    channel,
                    link: root::link::Event::Up(jig_domain_link::LinkUp::Logins { logins: Box::new([]) }),
                })]
            }
            root::Delivery::Store(load) => {
                store.ask(StoreOut::Engine(load));
                Vec::new()
            }
            root::Delivery::ConnectorLoad { number, after } => {
                store.ask(StoreOut::ConnectorLoad { number, after });
                Vec::new()
            }
            root::Delivery::Assemble(Assemble::Answer { to, key, part, .. }) => {
                let answer = peers.peers.protocol.answer(to.into_token(), key, &part, true);
                peers.calls.push(part);
                answer.into_iter().map(Input::Event).collect()
            }
            root::Delivery::ApplicationDocument { .. }
            | root::Delivery::ApplicationRead { .. }
            | root::Delivery::Application { .. }
            | root::Delivery::Party(_)
            | root::Delivery::Assemble(_)
            | root::Delivery::EngineApplication(_)
            | root::Delivery::AssignedJob { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::ProjectMade { .. }
            | root::Delivery::Host { .. }
            | root::Delivery::CallBusy { .. }
            | root::Delivery::CallAnswer { .. }
            | root::Delivery::Connector(..)
            | root::Delivery::Resume(_)
            | root::Delivery::Message { .. } => Vec::new(),
            root::Delivery::Hosting(_) => panic!("root consumes fleet continuations"),
        })
    }

    fn poll(
        peers: &mut Neighbours,
        _: &mut [System; 2],
        store: &mut Store,
        clock: Clock,
        ready: bool,
    ) -> Result<Vec<Input<root::Event>>, Violation> {
        let mut events = Vec::new();
        for answer in store.answers() {
            match answer {
                Up::Root(event) => {
                    events.push(Input::Event(event));
                }
                Up::Ask(_) => panic!("adapter follows its own page continuations"),
            }
        }
        if ready {
            for (key, ask) in std::mem::take(&mut peers.pending_asks) {
                events.push(Input::Event(scenarios::party_ask(peers, key, ask)));
            }
            if !peers.account_ready {
                peers.account_ready = true;
                events.push(Input::Event(root::Event::Engine(jig_domain_core::Event::Application(
                    application::In::Period { project: 1, period: 1, budget: 1000, next: None },
                ))));
                events.extend(
                    peers::account(accounts::ToComponent::Want { account: 1 }, Duration::from_secs(60))
                        .into_iter()
                        .map(|event| Input::Event(root::Event::Engine(core::Event::Account(event)))),
                );
            }
            for mut event in peers.peers.tick(store, Time::from_nanos(clock.now)) {
                // These stories need a Finite caller rather than a conversation.
                if matches!(
                    peers.scenario,
                    Some(
                        Scenario::RunBudget
                            | Scenario::Grace
                            | Scenario::ShrinkingPool
                            | Scenario::QueryWatchedWhileTasksEnd
                    )
                ) && let root::Event::Engine(core::Event::Party(core::engine::party::In::Act { act, .. })) =
                    &mut event
                    && let jig::ops::Actor::Party { key: CALLER_KEY, .. } = act.by
                    && let Some(jig::ops::Op::Create { batch: jig::ops::Batch::People(batch) }) = act.ops.get_mut(0)
                {
                    batch[0].flags.conversation = false;
                }
                events.push(Input::Event(event));
            }
        }
        Ok(events)
    }

    fn submitted(peers: &mut Neighbours, store: &Store, clock: Clock) -> Result<(), Violation> {
        peers.observer.submitted(clock.now, store).map_err(finding)?;
        Ok(())
    }
    fn observed(
        peers: &mut Neighbours,
        systems: &[System; 2],
        store: &Store,
        clock: Clock,
    ) -> Result<Vec<jig_conformance::referee::Observed>, Violation> {
        peers.observer.durable(clock.now, store).map_err(finding)?;
        peers.observer.systems(clock.now, systems).map_err(finding)?;
        peers.observer.workers(clock.now, &peers.peers.workers).map_err(finding)?;
        let mut observed = std::mem::take(&mut peers.routes);
        observed.extend(peers.observer.take());
        for seen in &mut observed {
            if let jig_conformance::referee::Observed::ColdStore { receipts } = seen {
                Neighbours::cold_receipts(store, receipts);
            }
        }
        Ok(observed)
    }

    fn ready(domain: &Engine) -> bool {
        domain.ready()
    }
    fn quiescent(domain: &Engine) -> bool {
        domain.quiescent()
    }
    fn reclaim(domain: &mut Engine) {
        domain.reclaim();
    }
    fn maximum(_: &Config) -> u64 {
        CONFORMANCE_HEAP_CEILING
    }
}

pub mod actions;
pub mod replay;
pub mod scenarios;

pub mod negative;

fn run_budget_script() -> Box<[Script]> {
    let mut script = vec![Script::Wait];
    for session in 0..8 {
        script.push(Script::Turn {
            body: format!("session {session}").into_bytes().into_boxed_slice(),
            cost: 2,
            read: None,
        });
    }
    for child in 0..4 {
        script.push(Script::Turn {
            body: format!("sub-agent {child}").into_bytes().into_boxed_slice(),
            cost: 1,
            read: None,
        });
    }
    script.push(Script::Park);
    script.into_boxed_slice()
}

pub mod deletion;

// Recording observers check durable rows and release fences before the harness referee.
fn finding(why: String) -> Violation {
    Violation { promise: Promise::Commit, why }
}
