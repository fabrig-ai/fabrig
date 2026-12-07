//! Store-family deletion stories (jig/docs/design/domain/people/acts.md, 2, and jig/docs/design/domain/people/README.md, 7).
use crate::SendStory;
use crate::{Config, actions::World};
use jig_conformance::Cut;
use jig_domain_accounts as accounts;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{List, ReplyTo, Token};

/// Each durable store owner is exercised with its own project deletion.
#[derive(Clone, Copy, Debug)]
pub enum Family {
    Core,
    Tasks,
    People,
    Notes,
    Accounts,
    Application,
}

/// Every owner participating in the deletion contract.
pub const FAMILIES: [Family; 6] =
    [Family::Core, Family::Tasks, Family::People, Family::Notes, Family::Accounts, Family::Application];

fn drain(world: &mut World) {
    world.drain().unwrap_or_else(|error| panic!("deletion story: {error:?}"));
}
const PARTY_REPLY_BASE: u64 = 9000;

fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) {
    world.send_story(jig_core_kit::fixtures::party_ask(
        PARTY_REPLY_BASE,
        world.peers.parties[0].sign_in.expect("owner signed in"),
        key,
        ask,
    ));
    drain(world);
}
fn remove_project(world: &mut World, key: u8) {
    world.send_story(root::Event::Engine(jig_domain_core::Event::Application(
        jig_core_kit::fixtures::deployment_event(
            1,
            [key; 16],
            ReplyTo::new(Token::new(9500 + u64::from(key))),
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::RemoveProject { grace: None },
        ),
    )));
    drain(world);
}
fn row(world: &World, task: u64) -> &tasks::TaskRecord {
    world
        .store
        .rows
        .values()
        .find_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) =
                record
                && row.number == task
            {
                Some(row.as_ref())
            } else {
                None
            }
        })
        .expect("story task retained")
}
fn ready(world: &mut World) {
    drain(world);
    if world.peers.assignments.is_empty() {
        world.advance(6_000_000_000);
        drain(world);
        world.advance(1_000_000_000);
        drain(world);
    }
    assert!(!world.peers.assignments.is_empty(), "initial chat assigned");
}
fn adoption(world: &mut World) {
    world.send_story(root::Event::Connector {
        number: 1,
        event: connector::Event::Adopt {
            project: 1,
            resource: jig_test_connector_kit::path(1, 1),
            role: connector::ResourceRole::Participating,
        },
    });
    drain(world);
    assert!(
        world.store.rows.keys().any(|key| matches!(
            key,
            root::Key::Connector { key: connector::RecordKey::Adoption { project: 1, .. }, .. }
        ))
    );
}
fn proposal_rows(world: &mut World) {
    let (task, attempt) = world.peers.assignments[0];
    world.send_story(root::Event::EffectCall {
        to: ReplyTo::new(Token::new(9802)),
        key: core::CallKey { task, attempt, completion: 1, position: 0 },
        number: 1,
        effect: jig_core_kit::world::World::effect(),
        deadline: skein_lib::Wall::from_nanos(world.clock().now + 1_000_000_000),
        proposal: Some(b"ask the owner".as_slice().into()),
    });
    drain(world);
    let proposal = row(world, task).proposal.as_ref().expect("task proposal kept").number;
    ask(
        world,
        34,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(task),
                proposal,
                decision: people::ProposalDecision::Reject { reason: b"decline effect".as_slice().into() },
                running: None,
            },
        ),
    );
    assert!(
        world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::ProposalDecision { .. }))))
    );
}
fn core_rows(world: &mut World) {
    proposal_rows(world);
    crate::actions::say(world, 30);
    drain(world);
    let task = world.peers.assignments[0].0;
    world.send_story(root::Event::connector_up(
        jig_core_kit::fixtures::CONNECTOR,
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Stalled,
            source: None,
        }),
    ));
    drain(world);
    let revision = row(world, task).revisions.hold;
    ask(
        world,
        33,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideEscalation {
                task,
                revision,
                decision: people::EscalationDecision::Reject { reason: b"keep held".as_slice().into() },
            },
        ),
    );
    for present in [
        world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::Turn { .. })))),
        world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::Terminal { .. })))),
        world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::EscalationDecision { .. })))),
    ] {
        assert!(present, "turn, terminal and escalation decision are kept");
    }
}
fn people_rows(world: &mut World) {
    let task = world.peers.assignments[0].0;
    ask(
        world,
        31,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Conversation { task, through: 1 } },
        ),
    );
    let chat =
        jig_test_profile::fixtures::create_chat(&world.systems.creating, 1, 0, b"ended conversation".as_slice().into());
    ask(world, 35, chat);
    let other = world
        .store
        .rows
        .values()
        .find_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record
                && row.number != task
            {
                Some(row.number)
            } else {
                None
            }
        })
        .expect("second conversation");
    ask(
        world,
        36,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task: other, reason: b"closed".as_slice().into(), grace: None },
        ),
    );
    ask(
        world,
        37,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Conversation { task: other, through: 1 } },
        ),
    );
    for present in [
        world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::People(people::Key::ReadConversation { .. })))),
        world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::People(people::Key::EndedRead { .. })))),
    ] {
        assert!(present, "live and ended conversation positions are kept");
    }
    adoption(world);
}
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn task_rows(world: &mut World) {
    let (task, attempt) = world.peers.assignments[0];
    let mut authority = row(world, task).authority.clone();
    authority.budget.spend = 10;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.send_story(crate::actions::run_act(
        world,
        core::CallKey { task, attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9800)),
        ops::Op::Create {
            batch: ops::Batch::Tasks(Box::new([core::Delegate {
                wake_mark: false,
                recipe: None,
                recipes: None,
                charter: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: tasks::Deadline::Named,
                label: 0,
                flags: tasks::Flags { listed: true, ..tasks::Flags::PLAIN },
                tracked: None,
                budget: people::Budget::Named,
                executor: tasks::Executor::Agent { charter: 1 },
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"delegate".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                authority,
                llm: None,
                symbolic_grants: Box::new([]),
                dependencies: Box::new([]),
                wake: Some(tasks::WakePolicy::DEFAULT),
            }])),
        },
        None,
    ));
    drain(world);
    let child = world
        .store
        .rows
        .values()
        .find_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record
                && row.number != task
            {
                Some(row.number)
            } else {
                None
            }
        })
        .expect("delegate created");
    ask(
        world,
        40,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task: child, reason: b"done".as_slice().into(), grace: None },
        ),
    );
    let mut dependent = jig_test_profile::fixtures::people_member(b"ended input", 1);
    dependent.inputs = Box::new([child]);
    dependent.flags.listed = true;
    ask(
        world,
        43,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::People(Box::new([dependent])),
            },
        ),
    );
    assert!(world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::Stub(_))))));
    world.send_story(root::Event::Connector {
        number: 1,
        event: connector::Event::System(connector::SystemEvent::Pool {
            path: jig_test_connector_kit::path(1, 2),
            slots: 2,
            lost: Box::new([]),
        }),
    });
    drain(world);
    ask(
        world,
        41,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetPool { person: 1, budget: 500 },
        ),
    );
    ask(
        world,
        42,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    assert!(world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::Ended(_))))));
    assert!(
        world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::PlacedHold(_)))))
    );
}
fn note_rows(world: &mut World) {
    let (task, attempt) = world.peers.assignments[0];
    world.send_story(crate::actions::run_act(
        world,
        core::CallKey { task, attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9801)),
        ops::Op::Note {
            entry: notes::New {
                name: 0,
                scope: notes::Scope::Project { project: 1 },
                description: b"project note".as_slice().into(),
                body: b"kept learning".as_slice().into(),
                references: List::with_capacity(1),
                author: notes::Author::Task { task, attempt },
            },
            recalled: None,
            headline: None,
            records: Box::new([]),
        },
        None,
    ));
    drain(world);
    assert!(
        world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Notes(notes::Key::Entry { .. }))))
    );
    assert!(
        world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::Notes(notes::Key::Line { .. }))))
    );
}

/// Build the family's rows through admitted engine requests before arming deletion cuts.
#[must_use]
pub fn prepared(family: Family, seed: u64) -> World {
    let mut world = crate::world(Config::new(seed, false, 2, None).deleting(), seed);
    ready(&mut world);
    match family {
        Family::Core => core_rows(&mut world),
        Family::Tasks => task_rows(&mut world),
        Family::People => people_rows(&mut world),
        Family::Notes => note_rows(&mut world),
        Family::Accounts => {
            let uses: Box<[_]> = if seed.is_multiple_of(2) {
                Box::new([people::Use::Project(1)])
            } else {
                Box::new([people::Use::Project(1), people::Use::Party(1)])
            };
            ask(
                &mut world,
                32,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Own,
                    jig_domain_contract::ops::Op::AccountChange {
                        holder: people::AccountHolder::Deployment,
                        change: people::AccountChange::SetUses { account: 0, uses: Some(uses) },
                    },
                ),
            );
            assert!(world.store.rows.values().any(|record| matches!(record,
                root::Record::Core(core::Record::Accounts(accounts::Stored::Account { uses: Some(uses), .. }))
                if uses.contains(&accounts::Use::Project(1)))));
        }
        Family::Application => adoption(&mut world),
    }
    world
}

/// Close the project by its deployment act and wait for every kept deletion step.
pub fn remove(world: &mut World) {
    let tasks: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) =
                record
            {
                Some(row.number)
            } else {
                None
            }
        })
        .collect();
    remove_project(world, 50);
    // A cut before the acknowledgement can lose the answer; the kept deletion still ends whole.
    assert!(
        world.peers.acts.contains(&people::Outcome::ProjectRemoved { project: 1 })
            || !world.outcome().crashes.is_empty(),
        "deployment act answered unless its delivery was cut"
    );
    for _ in 0..4 {
        if !world
            .store
            .rows
            .keys()
            .any(|key| matches!(key, root::Key::Core(core::Key::People(people::Key::Deletion(1)))))
        {
            break;
        }
        world.advance(6_000_000_000);
        drain(world);
    }
    assert!(
        !world.store.rows.keys().any(|key| matches!(key, root::Key::Core(core::Key::People(people::Key::Deletion(1))))),
        "deletion ended whole: {:?}, ready {}, phase {:?}, failure {:?}, phases {:?}",
        world.outcome(),
        world.domain.ready(),
        world.domain.start_phase(),
        world.domain.start_failure(),
        world.peers.start_phases
    );
    assert!(
        world.store.rows.contains_key(&root::Key::Core(core::Key::People(people::Key::Deleted(1)))),
        "number-only mark outlives deletion"
    );
    for (key, record) in &world.store.rows {
        if let Some(name) = jig_core_kit::conformance::naming::naming(key, record) {
            assert!(
                (name.project != Some(1) && !name.task.is_some_and(|task| tasks.contains(&task)))
                    || name.outlives.is_some(),
                "deleted project row: {name:?}"
            );
        }
    }
    assert!(
        !world.store.rows.keys().any(|key| matches!(
            key,
            root::Key::Connector { key: connector::RecordKey::Adoption { project: 1, .. }, .. }
        )),
        "connector released the project"
    );
    for record in world.store.rows.values() {
        if let root::Record::Core(core::Record::Accounts(accounts::Stored::Account { uses: Some(uses), .. })) = record {
            assert!(!uses.contains(&accounts::Use::Project(1)) || uses.len() == 1, "shared account loses project use");
        }
    }
    crate::actions::stop(world);
    drain(world);
    assert!(!world.peers.drained.is_empty(), "engine drained after deletion");
}

/// The focused family story, with its referee retained throughout.
#[must_use]
pub fn run(family: Family, seed: u64, cut: Cut) -> World {
    let mut world = prepared(family, seed);
    world.cut(cut);
    remove(&mut world);
    world
}
