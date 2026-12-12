//! A separate retention model follows each commit and cold restart.
use jig_core_world::{
    fixtures,
    world::{Setup, World},
};
use jig_domain_core::engine::application;
use jig_domain_core::{self as core, settings};
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_domain::test_support as domain_test;
use skein_lib::{ReplyTo, Rng, Token};
use skein_world::{sweep::cases, this_test};
use std::{
    collections::{BTreeMap, BTreeSet},
    convert::Infallible,
};

mod binding;

const PROJECT: u32 = 1;
const NAME: &[u8] = b"implementer";

fn set(revision: u64) -> core::ProjectCharters {
    core::ProjectCharters {
        composed: Box::new([]),
        project: PROJECT,
        revision,
        source: Box::from(revision.to_be_bytes()),
        charters: Box::new([core::ProjectCharter {
            runs: None,
            name: NAME.into(),
            settings: NAME.into(),
            instructions: Box::from(b"Be careful.".as_slice()),
            parts: Box::new([]),
        }]),
    }
}

fn make(world: &mut World, template: &tasks::TaskRecord, standing: bool) -> u64 {
    let number =
        core::fresh(&mut domain_test::core_mut(&mut world.domain).counters, core::Family::Task).expect("task numbers");
    let mut authority = template.authority.clone();
    authority.budget.spend = 1;
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply: Some(ReplyTo::new(Token::new(number))),
            creator: template.requester,
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: tasks::Deadline::Named,
                label: 0,
                flags: tasks::Flags {
                    ended_by: if standing { tasks::EndedBy::Standing } else { tasks::EndedBy::Result },
                    ..tasks::Flags::PLAIN
                },
                number,
                project: PROJECT,
                executor: template.executor(),
                llm: None,
                spec: template.spec.clone(),
                contract: template.contract.clone(),
                authority,
                numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
                funder: template.funder,
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        }),
    )));
    assert!(
        world.domain.core().tasks.task(number).is_some(),
        "creation refused: {:?}",
        world.domain.core().tasks.capacity_refusals(),
    );
    number
}

fn end(world: &mut World, task: u64, by: tasks::Party) {
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Control {
            reply: ReplyTo::new(Token::new(task)),
            by,
            control: jig_domain_contract::procedures::Control::Cancel(tasks::Cancel {
                task,
                reason: Box::new([]),
                grace: None,
                message: None,
            }),
        }),
    )));
    assert!(world.domain.core().tasks.task(task).is_none(), "an unclaimed task ends");
}

struct Live {
    revision: u64,
    standing: bool,
}

fn agree(world: &World, newest: u64, live: &BTreeMap<u64, Live>) {
    let core = world.domain.core();
    assert_eq!(core.project_charters(PROJECT), newest);
    let mut expected: BTreeSet<u64> = live.values().map(|task| task.revision).filter(|rev| *rev != 0).collect();
    if newest != 0 {
        expected.insert(newest);
    }
    let kept: BTreeSet<u64> = world
        .store
        .rows
        .keys()
        .filter_map(|key| match key {
            root::Key::Core(core::Key::Core(core::CoreKey::Settings(settings::Key::ProjectCharters {
                project: PROJECT,
                revision,
            }))) => Some(*revision),
            _ => None,
        })
        .collect();
    assert_eq!(expected, kept, "exactly the held sets are durable");
    for revision in 1..=newest {
        let expected = expected.contains(&revision).then(|| set(revision));
        assert_eq!(core.project_charter_set(PROJECT, revision), expected.as_ref());
    }
    assert_eq!(core.tasks.view_tasks().len(), live.len());
    for (number, task) in live {
        let row = core.tasks.task(*number).expect("model's live agent");
        assert_eq!(row.charters, task.revision);
        assert_eq!(row.scope().cloned(), (task.revision != 0).then(|| tasks::CharterRef::Project(NAME.into())));
    }
}

#[test]
fn random_charter_sets_tasks_ends_and_restarts_keep_exactly_the_held_revisions() {
    cases(
        this_test!("random_charter_sets_tasks_ends_and_restarts_keep_exactly_the_held_revisions"),
        1720..1728,
        |seed| {
            let mut rng = Rng::new(seed);
            let (mut config, _) = jig_core_world::world::fixture(seed, false);
            config.core.defaults.charters[0].name = Some(NAME.into());
            let restart = |world: &mut World| world.restart_with(jig_core_world::clone_configuration(&config));
            let mut setup =
                Setup { seed, configuration: Some(jig_core_world::clone_configuration(&config)), ..Setup::default() };
            // Each step can create one live task; the model never runs out of task slots.
            setup.limits.engine.tasks.tasks = 24;
            setup.limits.engine.tasks.project_tasks = 24;
            let mut world = World::new(setup);
            let task = world.task();
            let template = world.domain.core().tasks.task(task).expect("fixture agent").clone();
            fixtures::finish_chat(&mut world, 0, b"fixture finished");
            end(&mut world, task, template.requester);
            // No worker reconnects: the model can end tasks without simulating a worker's stop.
            restart(&mut world);
            let mut live = BTreeMap::new();
            let mut newest = 0;
            agree(&world, newest, &live);
            for _ in 0..24 {
                match rng.below(4) {
                    0 => {
                        newest += 1;
                        let followers = if rng.below(2) == 0 {
                            Box::<[Box<[u8]>]>::from([])
                        } else {
                            for task in live.values_mut() {
                                if task.standing {
                                    task.revision = newest;
                                }
                            }
                            Box::new([NAME.into()])
                        };
                        world.send(root::Event::Engine(jig_domain_core::Event::Application(
                            application::In::Charters { set: set(newest), followers },
                        )));
                    }
                    1 => {
                        let standing = rng.below(2) == 0;
                        let number = make(&mut world, &template, standing);
                        live.insert(number, Live { revision: newest, standing });
                    }
                    2 => {
                        if let Some((&number, _)) = live.first_key_value() {
                            end(&mut world, number, template.requester);
                            live.remove(&number);
                        }
                    }
                    _ => restart(&mut world),
                }
                agree(&world, newest, &live);
            }
            Ok::<(), Infallible>(())
        },
    )
    .unwrap_or_else(|case| panic!("{case}"));
}
