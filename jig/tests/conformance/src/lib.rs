//! The testing application adapter (`domain/testing.md`, 5). Its peers report
//! outside observations; the conformance harness owns the engine and store.
#![forbid(unsafe_code)]
use core::engine::store as engine_store;
use jig_conformance::scenarios::Scenario;
use jig_conformance::{
    Application, Clock, Fixture, Harness, Input, Output, Party, Played, Worker,
    referee::{Promise, Violation},
};
use jig_core_kit::Store;
use jig_core_kit::conformance::Observer;
use jig_core_kit::peers::{ENGINE_CHANNEL, own_worker};
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application};
use jig_domain_people as people;
use jig_fake_parties::{Act, Ask, Role};
use jig_fake_workers::Script;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{Duration, Env, Queue, Time, Wall};

mod boundary;
mod systems;
pub use boundary::SendStory;
pub use systems::Neighbours;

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
        if let Some(number) = self.engine.then_some(1) {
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

/// One output of the testing root or its protocol stand.
#[derive(Debug)]
pub enum Delivery {
    Held(root::Delivery),
    Peer(Peer),
    Staged(jig::requests::Ask),
    Busy(Box<root::Event>),
}

fn env(config: &Config, clock: Clock) -> Env<root::Limits> {
    Env { now: Time::from_nanos(clock.now), wall: Wall::from_nanos(clock.now), limits: config.limits }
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

impl Engine {
    fn step(&mut self, config: &Config, clock: Clock, input: Input<root::Event>) {
        let env = env(config, clock);
        let mut input = negative::input(self, config, clock, input);
        if self.start_phase() == Some(core::start::Phase::LoadCore)
            && let Input::Event(root::Event::Engine(core::Event::Store(engine_store::In::Loaded {
                result: engine_store::Answer::Rows(engine_store::Rows::Start { items, next }),
                ..
            }))) = &mut input
        {
            if items.iter().any(|item| {
                matches!(item, engine_store::Item::Record(core::Record::Core(core::CoreRecord::Deployment(_))))
            }) {
                self.fixture = None;
            }
            if next.is_none()
                && let Some(rows) = self.fixture.take()
            {
                // The empty-store fixture is not durable until the seed's first commit.
                let mut page = std::mem::take(items).into_vec();
                page.extend(rows.iter().map(|row| match row {
                    root::Record::Core(row) => engine_store::Item::Record(row.clone()),
                    root::Record::Connector { .. } => unreachable!("accounts fixture belongs to the core"),
                }));
                *items = page.into_boxed_slice();
                self.journal = rows;
            }
        }
        match input {
            Input::Event(event) => root::step(self, &env, event),
            Input::Committed(number) => root::step(self, &env, root::Event::Committed { number, fill: 0 }),
            Input::Failed(number) => root::step(self, &env, root::Event::Failed { number }),
        }
    }

    fn release(&mut self, config: &Config, clock: Clock) -> Vec<Output<root::Write, Delivery>> {
        let mut queue = Queue::with_capacity(128);
        root::release_ports(self, &env(config, clock), &mut queue);
        let mut outputs = Vec::new();
        while let Some(request) = queue.pop() {
            outputs.push(match request {
                root::Request::Workers(_)
                | root::Request::StoreCatalogue { .. }
                | root::Request::ClientsCatalogue { .. } => continue,
                root::Request::Commit { number, mut writes } => {
                    let mut rows = Vec::new();
                    while let Some(write) = writes.pop() {
                        rows.push(write);
                    }
                    rows.extend(std::mem::take(&mut self.journal).into_vec().into_iter().map(root::Write::Save));
                    Output::Commit { number, writes: rows.into_boxed_slice() }
                }
                root::Request::Deliver(delivery) => Output::Deliver(Delivery::Held(delivery)),
                root::Request::Staged(ask) => Output::Deliver(Delivery::Staged(ask)),
                root::Request::Assemble(value) => Output::Deliver(Delivery::Peer(Peer::Hosting(value))),
                root::Request::Party(value) => Output::Deliver(Delivery::Peer(Peer::Party(value))),
                root::Request::ApplicationNow(value) => Output::Deliver(Delivery::Peer(Peer::Application(value))),
                root::Request::Account(value) => Output::Deliver(Delivery::Peer(Peer::Account(value))),
                root::Request::Busy { event } => Output::Deliver(Delivery::Busy(event)),
                root::Request::Stop => Output::Stop,
            });
        }
        negative::released(self, config, clock, outputs)
    }
}

impl Application for Testing {
    type Domain = Engine;
    type Store = Store;
    type Config = Config;
    type Systems = Neighbours;
    type Event = root::Event;
    type Output = Delivery;

    fn build(config: &Config) -> Engine {
        let (mut configuration, limits) = config.root();
        configuration.resource_kinds[0] = jig_test_profile::resource_kinds();
        let fixture = jig_test_profile::fixtures::account_rows(&configuration.core.settings.llm_providers);
        let domain = root::Domain::new(configuration, &limits);
        Engine { root: domain, fixture: Some(fixture), journal: Box::new([]) }
    }

    fn step(domain: &mut Engine, config: &Config, clock: Clock, input: Input<root::Event>) {
        domain.step(config, clock, input);
    }

    fn release(domain: &mut Engine, config: &Config, clock: Clock) -> Vec<Output<root::Write, Delivery>> {
        domain.release(config, clock)
    }

    fn due(domain: &Engine, config: &Config, clock: Clock) -> Option<root::Event> {
        root::due(domain, &env(config, clock))
    }

    fn reclaim(domain: &mut Engine) {
        domain.reclaim();
    }

    fn peer(output: Delivery) -> Played<Self> {
        boundary::peer(output)
    }

    fn event(input: core::Event) -> root::Event {
        root::Event::Engine(input)
    }
}

fn worker_script(scenario: Option<Scenario>) -> Box<[Script]> {
    match scenario {
        Some(Scenario::QueryWatchedWhileTasksEnd) => {
            Box::new([Script::Wait, Script::Finish { report: b"query task done".as_slice().into() }]) as Box<[Script]>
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
    }
}

#[must_use]
pub fn fixture(config: &Config) -> Fixture<Testing> {
    let script = worker_script(config.scenario);
    let (configuration, limits) = config.root();
    let mut observer = Observer::new(&configuration).into_inner();
    if config.scenario == Some(Scenario::OtherHand) {
        observer
            .referee
            .policy
            .participating
            .insert(jig_conformance::referee::Name { connector: 1, path: vec![vec![1], vec![1]] });
    }
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
    let finite = matches!(
        config.scenario,
        Some(Scenario::RunBudget | Scenario::Grace | Scenario::ShrinkingPool | Scenario::QueryWatchedWhileTasksEnd)
    );
    let create = if finite {
        jig_test_profile::fixtures::create_report(&creating, 1, 0, Box::new([]))
    } else {
        jig_test_profile::fixtures::create_chat(&creating, 1, 0, Box::new([]))
    };
    let Some(jig::ops::Op::Create { batch: jig::ops::Batch::People(members) }) =
        create.ops.into_boxed().into_iter().next()
    else {
        unreachable!("the scenario's create template")
    };
    let party = Party {
        project: 1,
        role: Role::Owner,
        first_to: 10_000,
        script: Box::new([
            Act::SignIn { provider: 0, subject: 7_u64.to_be_bytes().into() },
            Act::Request { key: CALLER_KEY, ask: Ask::Chat { words: b"work".as_slice().into() } },
        ]),
        create: members.into_iter().next(),
        goal_label: jig_client_test_records::GOAL,
    };
    let channels = config
        .engine
        .then_some(ENGINE_CHANNEL)
        .into_iter()
        .chain((0..config.workers).map(|index| 7 + u64::from(index)));
    let validity = Duration::from_secs(60);
    Fixture {
        store: Store::starting(&config.limits, &configuration.core.settings.models),
        observer,
        workers: channels
            .enumerate()
            .map(|(position, channel)| Worker {
                position: u32::try_from(position).expect("bounded workers"),
                channel,
                local: channel == ENGINE_CHANNEL,
                slots: 1,
                bounds: jig_test_profile::fixtures::bounds(),
                scripts: (0..8).map(|_| script.clone()).collect(),
            })
            .collect(),
        parties: Box::new([party]),
        opening: Box::new([
            core::Event::Application(application::In::Period { project: 1, period: 1, budget: 1000, next: None }),
            jig_conformance::core::peers::account(accounts::ToComponent::Want { account: 1 }, validity)
                .map(core::Event::Account)
                .expect("opening account grant"),
        ]),
        validity,
        maximum: CONFORMANCE_HEAP_CEILING,
    }
}

#[must_use]
pub fn world(config: Config, seed: u64) -> Harness<Testing> {
    Harness::new(config, fixture(&config), seed)
}

#[must_use]
pub fn traced_world(config: Config, seed: u64, enabled: bool) -> Harness<Testing> {
    Harness::with_trace(config, fixture(&config), seed, enabled)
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
