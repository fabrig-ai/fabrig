//! Ops's root and connector bindings for jig's conformance loop (domain/testing.md, 5).
mod application;
pub(crate) mod config;
pub use config::chat;
pub(crate) use config::own_worker_limits;
#[cfg(test)]
mod creating;
mod documents;
mod observations;
mod ports;
pub use ports::{Entrance, Ops, Systems, fixture, send, world};
mod scripts;
pub use scripts::agent_bounds;
mod scenarios;
pub(crate) mod store;
mod systems;

use jig_conformance::Clock;
use jig_conformance::referee as r;
use jig_domain_core as core;
use jig_domain_core::engine::application as application_port;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_ops_domain as root;
use jig_ops_domain_infrastructure as infra;
use jig_ops_domain_observability as obs;
use jig_ops_fake_production as production;
pub use observations::Store;
use skein_lib::{Duration, Env, ReplyTo, Time, Token, Wall};
use systems::Production;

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
pub struct Outside {
    applied: u64,
    observed: Vec<r::Observed>,
    application_observed: Vec<r::Observed>,
    application_requests: bool,
    pub sign_in: Option<u64>,
    scenario: Option<scenarios::State>,
    role_widened: bool,
    pub results: Vec<u64>,
    delivered_results: std::collections::BTreeSet<u64>,
    pending_results: Vec<(u64, u64, u64)>,
    pub entries: Vec<(u64, u16)>,
    pub accepted: Vec<u64>,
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
    protocol: crate::protocol::Stand,
    asked_accept: std::collections::BTreeSet<(u64, u64)>,
}

// The most held of this world's stories, all binaries counting:
// 14,778,622 bytes at jig 4cd5d46966, in
// application_documents::a_remediations_panel_says_restarting_then_waiting_for_healthy
// and application_documents::an_incidents_subject_follows_an_alert_to_its_resolution.
// A ceiling, a quarter above, rounded up to two significant digits
// (skein's testing-strategy.md, 6); it moves by hand only in the commit
// of a real change that passes it, never on a type's size.
const OPS_HEAP_CEILING: u64 = 19_000_000;

fn env(config: &Config, clock: Clock) -> Env<root::Limits> {
    Env { now: Time::from_nanos(clock.now), wall: Wall::from_nanos(clock.now), limits: config.limits }
}

/// Native client facts share the independent submitted-row durability check.
pub(crate) fn client_document(peers: &mut Outside, store: &Store, document: &root::ClientDocument) {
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
pub fn night(seed: u64, cut: jig_conformance::Cut) -> jig_conformance::Harness<ports::Ops> {
    let configuration = Config::new(seed, Story::Night);
    let retry = configuration.limits.infrastructure.retry_after_seconds * 1_000_000_000;
    let mut world = ports::world(configuration, seed);
    world.cut(cut);
    world.drain().expect("cold ops root");
    world.send(Entrance::Event(root::Event::Infrastructure(infra::Event::Names {
        project: 1,
        task: 1,
        resources: Box::new([infra::Resource::Service(infra::Service::new(
            b"staging".as_slice().into(),
            b"checkout".as_slice().into(),
        ))]),
    })));
    world.drain().expect("infrastructure resource names");
    world.advance(1800 * 1_000_000_000);
    world.drain().expect("thirty minutes of staging observations");
    let mut child_authority = config::task_authority(10);
    child_authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let mut standing = config::task_authority(30);
    standing.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Procedure(1)]), tasks: 1, depth: 1 };
    world.give(core::Event::Application(application_port::In::StartRecurring {
        project: 1,
        authority: standing,
        template: tasks::RecurringTemplate {
            key: 1,
            overlap: tasks::RecurringOverlap::Skip,
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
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
    }));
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
    let mut world = ports::world(configuration, seed);
    world.cut(cut);
    world.drain().expect("cold ops root");
    world.send(Entrance::Event(root::Event::Infrastructure(infra::Event::Names {
        project: 1,
        task: 1,
        resources: Box::new([infra::Resource::Service(infra::Service::new(
            b"production".as_slice().into(),
            b"checkout".as_slice().into(),
        ))]),
    })));
    world.give(core::Event::Party(core::engine::party::In::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(101)),
                    sign_in: world.systems.outside.sign_in.expect("on-call session"),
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
        world.send(Entrance::Event(root::Event::Observability(obs::Event::System(obs::SystemEvent::Alert {
            own: false,
            alert: obs::Alert {
                number,
                service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
                severity: 1,
            },
        }))));
    }
    world.drain().unwrap_or_else(|error| panic!("storm: {error:?}\n{}", world.trace.join("\n")));
    world.systems.production.inject_incident(&production::ServiceName::new("production", "checkout"));
    world.send(Entrance::Event(root::Event::Observability(obs::Event::System(obs::SystemEvent::Alert {
        own: false,
        alert: obs::Alert {
            number: 12,
            service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
            severity: 3,
        },
    }))));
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
        world.send(Entrance::Event(root::Event::Infrastructure(infra::Event::System(event))));
    }
    world.drain().unwrap_or_else(|error| panic!("result: {error:?}\n{}", world.trace.join("\n")));
    world.advance(1_000_000_000);
    world.drain().expect("read the result");
    if documents {
        let refreshed = world.systems.observability(obs::SystemRequest::Facts {
            service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
        });
        for event in refreshed {
            world.send(Entrance::Event(root::Event::Observability(obs::Event::System(event))));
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
        world.send(Entrance::Event(root::Event::Infrastructure(infra::Event::System(event))));
    }
    let refreshed = world.systems.observability(obs::SystemRequest::Facts {
        service: obs::Service::new(b"production".as_slice().into(), b"checkout".as_slice().into()),
    });
    for event in refreshed {
        observations::fact(&mut world.systems.outside.observed, &event);
        world.send(Entrance::Event(root::Event::Observability(obs::Event::System(event))));
    }
}

fn read_report(world: &mut jig_conformance::Harness<Ops>, cut: jig_conformance::Cut) {
    // The scripted client reads the committed archive under this fixture's
    // authenticated project-owner permission, without copying a live result.
    let sign_in = world.systems.outside.sign_in.expect("on-call session");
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
    world.systems.outside.results.push(task.number);
}

mod funding;

// Recording observers check durable rows and release fences before the harness referee.
