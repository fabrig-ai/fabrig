//! Temper's engine on jig's crash harness and outside referee.
//! The forge observes native API calls, and store snapshots are independent of
//! root state (jig's domain/testing.md, sections 5–6).
mod boundary;
mod config;
#[path = "../tests/support/heap_ceilings.rs"]
mod heap_ceilings;
pub mod link;
mod neighbours;
pub mod observations;
mod oracle;
mod scenarios;
pub mod stories;
pub mod systems;
#[cfg(test)]
mod tests;

use jig_conformance::{Application, Clock, Fixture, Harness, Input, Output, Played};
use jig_domain_core::engine as ports;
use jig_fake_workers as workers;
use neighbours::Neighbours;
use observations::Store;
use skein_lib::{Duration, Env, Queue, Time, Wall};
use std::collections::VecDeque;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

/// Scenario identity and seed retained across cold starts.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub seed: u64,
    pub scenario: Option<jig_conformance::scenarios::Scenario>,
    pub story: Option<stories::Story>,
    limits: engine::Limits,
    maximum: u64,
}
impl Config {
    #[must_use]
    pub fn new(seed: u64, scenario: Option<jig_conformance::scenarios::Scenario>) -> Self {
        Self::configured(seed, scenario, None)
    }
    #[must_use]
    pub fn for_story(seed: u64, story: stories::Story) -> Self {
        Self::configured(seed, None, Some(story))
    }
    fn configured(
        seed: u64,
        scenario: Option<jig_conformance::scenarios::Scenario>,
        story: Option<stories::Story>,
    ) -> Self {
        let limits = config::root(seed, scenario, story).1;
        let maximum = heap_ceilings::maximum(scenario, story);
        Self { seed, scenario, story, limits, maximum }
    }
}
/// One native event, one due fire pass, or one opaque host call for the stand.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "the world moves the root input whole")]
pub enum Event {
    Root(engine::Event),
    Fire,
    Retry,
    Call(skein_lib::Token, Box<jig_domain_link::LinkUp>),
}

pub fn send(world: &mut Harness<Temper>, event: engine::Event) {
    world.send(Event::Root(event));
}

#[derive(Debug)]
pub enum Delivery {
    Root(Box<engine::Request>),
    Workspace(Box<engine::Assignment>),
    StoryCall { name: u64, answer: [u8; 8] },
}

pub struct Temper;

pub struct Domain {
    root: engine::Domain,
    outputs: Queue<engine::Request>,
    deferred: VecDeque<engine::Event>,
}

fn env(config: &Config, clock: Clock) -> Env<engine::Limits> {
    Env { now: Time::from_nanos(clock.now), wall: Wall::from_nanos(clock.now), limits: config.limits }
}

impl Application for Temper {
    type Domain = Domain;
    type Store = Store;
    type Config = Config;
    type Systems = Neighbours;
    type Event = Event;
    type Output = Delivery;

    fn build(config: &Config) -> Domain {
        let (configuration, limits) = config::root(config.seed, config.scenario, config.story);
        Domain {
            root: engine::Domain::new(configuration, &limits).expect("valid engine configuration"),
            outputs: Queue::uncapped(),
            deferred: VecDeque::new(),
        }
    }

    fn step(domain: &mut Domain, config: &Config, clock: Clock, input: Input<Event>) {
        let environment = env(config, clock);
        let event = match input {
            Input::Event(Event::Root(event)) => event,
            Input::Event(Event::Retry) => domain.deferred.pop_front().expect("due deferred input"),
            Input::Event(Event::Call(channel, up)) => {
                temper_engine_domain_world::protocol::Protocol::opaque(&domain.root, &config.limits, channel, *up)
            }
            Input::Event(Event::Fire) => {
                engine::fire(&mut domain.root, &environment);
                return;
            }
            Input::Committed(number) => engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }),
            Input::Failed(number) => engine::Event::Store(engine::StoreInput::Uncommitted { number }),
        };
        if let Err(event) = engine::try_step(&mut domain.root, &environment, event) {
            domain.deferred.push_back(event);
        }
    }

    fn release(domain: &mut Domain, config: &Config, clock: Clock) -> Vec<Output<engine::Write, Self::Output>> {
        let environment = env(config, clock);
        engine::release(&mut domain.root, &environment, &mut domain.outputs);
        if domain.outputs.is_empty() {
            // A step's immediate door can be empty while the journal has a held value.
            engine::release(&mut domain.root, &environment, &mut domain.outputs);
        }
        let mut outputs = Vec::new();
        while let Some(request) = domain.outputs.pop() {
            boundary::application_evidence(&request, &mut outputs);
            outputs.push(match request {
                engine::Request::Store(engine::StoreRequest::Commit { number, writes }) => {
                    Output::Commit { number, writes }
                }
                engine::Request::Stop => Output::Stop,
                other => Output::Deliver(Delivery::Root(Box::new(other))),
            });
        }
        outputs
    }

    fn due(domain: &Domain, config: &Config, clock: Clock) -> Option<Event> {
        match engine::due(&domain.root, &env(config, clock)) {
            Some(engine::Due::Fire) => Some(Event::Fire),
            Some(engine::Due::Resume) => Some(Event::Root(engine::Event::Resume)),
            None => (!domain.deferred.is_empty()).then_some(Event::Retry),
        }
    }

    fn reclaim(domain: &mut Domain) {
        domain.root.reclaim();
    }

    fn peer(output: Self::Output) -> Played<Self> {
        match output {
            Delivery::Root(request) => boundary::peer(*request),
            own @ (Delivery::Workspace(_) | Delivery::StoryCall { .. }) => Played::Own(own),
        }
    }

    fn event(input: ports::Event) -> Event {
        Event::Root(boundary::event(input))
    }
}

impl Temper {
    #[must_use]
    pub fn ready(domain: &Domain) -> bool {
        domain.root.ready()
    }

    #[must_use]
    pub fn quiescent(domain: &Domain) -> bool {
        domain.root.quiescent()
    }

    #[must_use]
    pub fn store(config: &Config) -> Store {
        seeded(config, config::root(config.seed, config.scenario, config.story).0, None)
    }
}

fn seeded(
    config: &Config,
    configuration: engine::Config,
    mut observer: Option<&mut jig_conformance::core::Observer>,
) -> Store {
    use jig_conformance::Durable;
    use temper_engine_domain_world::fixtures;
    let accounts = fixtures::account_rows(&configuration.core.settings.llm_providers);
    let mut store = fixtures::first_start_over(Store::with_limits(&config.limits), configuration, &config.limits);
    #[cfg(test)]
    store.verify_connector_evidence();
    if let Some(observer) = &mut observer {
        observer.fresh_mark(0, &store.view(true)).expect("fixture's first start and wires");
    }
    store.seed(accounts, Box::new([]));
    if let Some(observer) = observer {
        observer.durable(0, &store.view(true)).expect("fixture's account rows");
    }
    store
}

#[must_use]
pub fn fixture(config: &Config) -> Fixture<Temper> {
    let (configuration, _) = config::root(config.seed, config.scenario, config.story);
    let policy = observations::policy(&configuration);
    let mut observer = jig_conformance::core::Observer::new(
        &configuration.core,
        jig_conformance::core::ConnectorPolicy { kinds: policy.kinds.clone(), owned: policy.owned.clone() },
    );
    observer.referee.policy = policy.into();
    let identity = forge::user_key(1, 7);
    Fixture {
        store: seeded(config, configuration, Some(&mut observer)),
        observer,
        workers: Box::new([jig_conformance::peers::Worker {
            channel: link::CHANNEL,
            position: 0,
            slots: config.limits.fleet.slots,
            local: false,
            bounds: temper_engine_domain_world::protocol::bounds(),
            scripts: scripts(config),
        }]),
        parties: Box::new([jig_conformance::peers::Party {
            project: 1,
            role: jig_fake_parties::Role::Owner,
            first_to: 90,
            script: Box::new([jig_fake_parties::Act::SignIn {
                provider: identity.provider,
                subject: identity.subject,
            }]),
            create: None,
            goal_label: 0,
        }]),
        opening: Box::new([
            ports::Event::Application(ports::application::In::Period {
                project: 1,
                period: 1,
                budget: 1000,
                next: None,
            }),
            ports::Event::Account(jig_domain_accounts::Event::Credential {
                number: 1,
                generation: 1,
                valid: Duration::from_secs(3600),
            }),
        ]),
        validity: Duration::from_secs(60),
        maximum: config.maximum,
    }
}

fn scripts(config: &Config) -> Vec<Box<[workers::Script]>> {
    use jig_conformance::scenarios::Scenario;
    let script: Box<[workers::Script]> = if config.story == Some(stories::Story::PersonWords) {
        Box::new([workers::Script::Silence { for_: Duration::from_secs(1) }, workers::Script::Park])
    } else if config.story.is_some() {
        Box::new([workers::Script::Wait, workers::Script::Finish { report: b"story done".as_slice().into() }])
    } else {
        match config.scenario {
            Some(Scenario::QueryWatchedWhileTasksEnd) => Box::new([
                workers::Script::Wait,
                workers::Script::Finish { report: b"query task done".as_slice().into() },
            ]),
            Some(Scenario::ConversationEndsWhileRead) => Box::new([
                workers::Script::Wait,
                workers::Script::Turn { body: b"conversation turn".as_slice().into(), cost: 1, read: None },
                workers::Script::Wait,
                workers::Script::Finish { report: b"conversation done".as_slice().into() },
            ]),
            Some(Scenario::Compound) => Box::new([workers::Script::Wait, workers::Script::Wait]),
            Some(Scenario::Grace) => Box::new([
                workers::Script::Wait,
                workers::Script::Wait,
                workers::Script::Finish { report: b"grace finished".as_slice().into() },
            ]),
            Some(jig_conformance::scenarios::Scenario::RunBudget) => {
                let mut values = vec![workers::Script::Wait];
                for index in 0..12 {
                    values.push(workers::Script::Turn {
                        body: format!("completion {index}").into_bytes().into(),
                        cost: if index < 8 { 2 } else { 1 },
                        read: None,
                    });
                }
                values.push(workers::Script::Park);
                values.into_boxed_slice()
            }
            Some(
                jig_conformance::scenarios::Scenario::OtherHand
                | jig_conformance::scenarios::Scenario::ChangedJudge
                | jig_conformance::scenarios::Scenario::StandingTask,
            ) => {
                Box::new([workers::Script::Wait, workers::Script::Finish { report: b"period done".as_slice().into() }])
            }
            _ => Box::new([workers::Script::Wait]),
        }
    };
    let mut scripts = Vec::<Box<[workers::Script]>>::new();
    if matches!(
        config.story,
        Some(
            stories::Story::ReviewedChange
                | stories::Story::RepairCi
                | stories::Story::OtherHand
                | stories::Story::LostMerge
        )
    ) || matches!(config.scenario, Some(Scenario::OtherHand | Scenario::ChangedJudge))
    {
        for words in [b"Small fix".as_slice(), b"Repair the failed check at change head"] {
            scripts.push(Box::new([
                workers::Script::ForBrief { contains: words.into() },
                workers::Script::Wait,
                workers::Script::FinishOutcome {
                    outcome: temper_engine_domain_world::protocol::Protocol::change_outcome(),
                },
            ]));
        }
    }
    scripts.extend((0..16).map(|_| script.clone()));
    scripts
}

fn work_caller(scenario: Option<jig_conformance::scenarios::Scenario>, story: Option<stories::Story>) -> bool {
    use jig_conformance::scenarios::Scenario;
    matches!(
        scenario,
        Some(
            Scenario::Compound
                | Scenario::RacingDecisions
                | Scenario::RunBudget
                | Scenario::StandingTask
                | Scenario::QueryWatchedWhileTasksEnd
                | Scenario::OtherHand
                | Scenario::ChangedJudge
        )
    ) || matches!(
        story,
        Some(
            stories::Story::ReviewedChange
                | stories::Story::RepairCi
                | stories::Story::OtherHand
                | stories::Story::LostMerge
                | stories::Story::GoalIssue
        )
    )
}

fn start_work(sign_in: u64, key: u8, way: &[u8], words: &[u8]) -> engine::Event {
    let mut start = engine::ways::work::creation(1, words.into());
    start.way = Some(way.into());
    start.values.budget = Some(jig_domain_people::TemplateBudget::Amount(100));
    engine::Event::Party(engine::PartyInput::Application {
        scope: jig_domain_people::ApplicationScope::Project(1),
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(u64::from(key))),
        sign_in,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: engine::Application::StartWork(Box::new(start)),
    })
}

pub(crate) fn chat(
    peers: &neighbours::StoryState,
    store: &Store,
    project: u32,
    words: &[u8],
) -> jig_domain_people::PartyIntent {
    let (configuration, limits) = config::root(peers.seed, peers.scenario, peers.story);
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.tasks.tree_tasks);
    temper_engine_domain_world::walking::configured_chat(
        &creating,
        &store.rows,
        limits.tasks.tree_tasks,
        project,
        words,
    )
}
