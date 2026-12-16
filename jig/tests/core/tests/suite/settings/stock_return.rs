//! A release's left-out stock model takes its name back from live work.
use super::*;
use jig_domain_authority as authority;
use jig_domain_tasks as tasks;

const PROJECT: u32 = 1;
const STOCK_INDEX: u8 = 8;
const STOCK_MODELS: u64 = 1 << STOCK_INDEX;
const OWN_MODELS: u64 = 1 << COLLISION_INDEX;
const OWN_LOW: u8 = 0;
const OWN_HIGH: u8 = 1;
const STOCK_MEDIUM: u8 = 1;
const NEWEST: u32 = 4;
const PROJECT_POLICY_CHANGE: u8 = 21;
const RETURN: u8 = 22;

fn distribution(config: &mut root::Config, own: &settings::CatalogueModel, efforts: &[&[u8]]) {
    let mut stock = own.clone();
    stock.number = COLLISION_STOCK;
    stock.source = settings::ModelSource::Stock;
    stock.model.efforts = efforts.iter().map(|name| Box::from(*name)).collect();
    stock.model.effort = Some(b"medium".as_slice().into());
    stock.model.output = own.model.output.checked_add(1).expect("stock has a different output bound");
    config.core.defaults.models = Box::new([config.core.defaults.models[0].clone(), stock]);
    config.core.settings.models = settings::catalogue::rows(&config.core.defaults.models);
}

fn open_period(world: &mut World) {
    world.send(root::Event::Engine(core::Event::Application(application::In::Period {
        project: PROJECT,
        period: 1,
        budget: 100,
        next: None,
    })));
}

fn model_return() -> settings::Item {
    settings::Item { setting: settings::Setting::Model(COLLISION_OWN), edit: settings::Edit::Removed }
}

fn project_with_own_model(world: &mut World, signed: u64) {
    let mut policy = world.domain.settings().policy(1).expect("project's starting policy").clone();
    policy.policy.ceiling.models = authority::Models::Named(OWN_MODELS);
    for role in &mut policy.policy.roles {
        role.authority.models = authority::Models::Named(OWN_MODELS);
    }
    let item = settings::Item {
        setting: settings::Setting::ProjectPolicy { project: PROJECT },
        edit: settings::Edit::Set(settings::Value::Policy(Box::new(policy))),
    };
    changed(&change(world, signed, PROJECT_POLICY_CHANGE, 1, Box::new([item])), 2);
}

fn stock_choice(position: u8, name: &[u8], held_default: bool) -> tasks::SavedEffort {
    tasks::SavedEffort {
        model: STOCK_INDEX,
        position: Some(position),
        name: skein_lib::Name::from_checked(name),
        held_default,
    }
}

fn assert_live(world: &mut World, choices: [(u64, u8, &[u8]); 2]) {
    let core = domain_test::core_mut(&mut world.domain);
    let policy = core.authority.policy(PROJECT).expect("project policy");
    assert_eq!(policy.ceiling.models, authority::Models::Named(STOCK_MODELS));
    for role in &policy.roles {
        assert_eq!(role.authority.models, authority::Models::Named(STOCK_MODELS));
    }
    for (number, effort, name) in choices {
        let task = core.tasks.task(number).expect("live task");
        assert_eq!(task.settings.task, NEWEST);
        assert_eq!(
            task.llm().expect("named model").main,
            Some(tasks::ModelEffort { model: STOCK_INDEX, effort: Some(effort), speed: None })
        );
        assert_eq!(task.effort_names(), Some([stock_choice(effort, name, false)].as_slice()));
        assert_eq!(task.authority.models, tasks::Models::Named(STOCK_MODELS));
    }
}

#[test]
fn a_stock_return_moves_and_saves_live_work_once() {
    const SAME_EFFORT: u8 = 31;
    const OWN_ONLY_EFFORT: u8 = 32;
    const ENDED: u8 = 33;
    const CANCEL: u8 = 34;
    const TASK_BUDGET: u64 = 20;
    const REORDER: u8 = 35;
    const STOCK_LOW: u8 = 0;
    let (mut world, mut config, own) = stock_collision(b"low");
    let signed = sign_in(&mut world);
    project_with_own_model(&mut world, signed);
    open_period(&mut world);
    let same = make_collision_task(&mut world, signed, SAME_EFFORT, &own.model.name, OWN_LOW, false, TASK_BUDGET);
    let fallback =
        make_collision_task(&mut world, signed, OWN_ONLY_EFFORT, &own.model.name, OWN_HIGH, false, TASK_BUDGET);
    let ended = make_collision_task(&mut world, signed, ENDED, &own.model.name, OWN_HIGH, false, TASK_BUDGET);
    let cancelled = ask(
        &mut world,
        signed,
        CANCEL,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            ops::Op::Cancel { task: ended, reason: Box::default(), grace: None },
        ),
    );
    assert!(matches!(cancelled, people::Reply::Outcome(people::Outcome::Cancelled { .. })), "{cancelled:?}");
    let mut reordered = own.clone();
    reordered.model.efforts.reverse();
    moving_change(&mut world, signed, REORDER, 2, set_model(reordered));
    for (number, position, name) in [(same, OWN_LOW, b"low".as_slice()), (fallback, OWN_HIGH, b"high".as_slice())] {
        let row = fixtures::live_row(&world, number);
        assert_eq!(row.settings.task, NEWEST - 1);
        assert_eq!(
            row.effort_names(),
            Some(
                [tasks::SavedEffort {
                    model: COLLISION_INDEX,
                    position: Some(position),
                    name: skein_lib::Name::from_checked(name),
                    held_default: false,
                }]
                .as_slice()
            )
        );
    }
    distribution(&mut config, &own, &[b"low", b"medium"]);
    restart(&mut world, jig_core_world::clone_configuration(&config));
    let signed = sign_in(&mut world);
    let before = world.commits.len();
    moving_change(&mut world, signed, RETURN, NEWEST - 1, model_return());
    let live_saves: Vec<_> = world.commits[before..]
        .iter()
        .flatten()
        .filter_map(|write| match write {
            root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => Some(row.number),
            _ => None,
        })
        .collect();
    assert_eq!(live_saves, [same, fallback]);
    let expected = [(same, STOCK_LOW, b"low".as_slice()), (fallback, STOCK_MEDIUM, b"medium".as_slice())];
    assert_live(&mut world, expected);

    restart(&mut world, config);
    assert!(world.domain.start_failure().is_none());
    assert_live(&mut world, expected);
    let signed = sign_in(&mut world);
    let reads::Answer::Ended(ended) = client_read(&mut world, signed, reads::Read::Task { task: ended }) else {
        panic!("ended task")
    };
    let reads::EndedValue::Task { document, .. } = ended.value else { panic!("ended task document") };
    let main = document.llm.expect("retained ended choice").first.main;
    assert_eq!(main.model, COLLISION_INDEX);
    assert_eq!(main.effort, skein_lib::Name::from_checked(b"high"));
}

fn set_model(value: settings::CatalogueModel) -> settings::Item {
    settings::Item {
        setting: settings::Setting::Model(value.number),
        edit: settings::Edit::Set(settings::Value::Model(Box::new(value))),
    }
}

fn advance_held(world: &mut World, signed: u64, key: u8) -> people::Reply {
    ask(
        world,
        signed,
        key,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            ops::Op::MoveToNewest { revision: 1 },
        ),
    )
}

#[test]
fn a_staying_stock_default_survives_restart_but_does_not_authorize_an_incompatible_move() {
    const MAKE: u8 = 31;
    const WITHOUT_MEDIUM: u8 = 32;
    const STAY: u8 = 33;
    const WITH_MEDIUM: u8 = 34;
    const ADVANCE: u8 = 35;
    let (mut world, mut config, own) = stock_collision(b"high");
    let signed = sign_in(&mut world);
    open_period(&mut world);
    let task = make_collision_task(&mut world, signed, MAKE, &own.model.name, OWN_HIGH, false, 20);
    distribution(&mut config, &own, &[b"low", b"medium"]);
    restart(&mut world, jig_core_world::clone_configuration(&config));
    let signed = sign_in(&mut world);
    changed(&change(&mut world, signed, RETURN, 1, Box::new([model_return()])), 2);
    let marked = [stock_choice(STOCK_MEDIUM, b"medium", true)];
    assert_eq!(fixtures::live_row(&world, task).effort_names(), Some(marked.as_slice()));

    restart(&mut world, config);
    let signed = sign_in(&mut world);
    let row = fixtures::live_row(&world, task);
    assert_eq!(row.settings, tasks::SettingsRevision { task: 1, run: None });
    assert_eq!(row.effort_names(), Some(marked.as_slice()));
    let stock = world
        .domain
        .settings()
        .value(settings::Setting::Model(COLLISION_STOCK))
        .and_then(settings::Value::as_model)
        .expect("returned stock model");
    let mut compatible = stock.clone();
    compatible.model.efforts.reverse();
    compatible.model.effort = Some(b"low".as_slice().into());
    let mut without = compatible.clone();
    without.model.efforts = Box::new([b"low".as_slice().into()]);
    changed(&change(&mut world, signed, WITHOUT_MEDIUM, 2, Box::new([set_model(without)])), 3);
    assert_eq!(
        advance_held(&mut world, signed, STAY),
        people::Reply::Outcome(people::Outcome::MovedToNewest { newest: 3, moved: 0, stayed: 1 })
    );
    assert_eq!(fixtures::live_row(&world, task).effort_names(), Some(marked.as_slice()));
    changed(&change(&mut world, signed, WITH_MEDIUM, 3, Box::new([set_model(compatible)])), 4);
    assert_eq!(
        advance_held(&mut world, signed, ADVANCE),
        people::Reply::Outcome(people::Outcome::MovedToNewest { newest: 4, moved: 1, stayed: 0 })
    );
    let row = fixtures::live_row(&world, task);
    assert_eq!(row.settings, tasks::SettingsRevision { task: 4, run: None });
    assert_eq!(row.effort_names(), Some([stock_choice(STOCK_MEDIUM, b"medium", false)].as_slice()));
}

#[test]
fn a_staying_task_runs_its_held_models_effort_by_name() {
    const PREPARATION_ROOM: u64 = 40;
    const MAKE: u8 = 31;
    const STOCK_LOW: u8 = 2;
    const HELD: u32 = 1;
    let (mut world, mut config, own) = stock_collision(b"high");
    open_period(&mut world);
    let signed = sign_in(&mut world);
    let task = make_collision_task(&mut world, signed, MAKE, &own.model.name, OWN_LOW, false, PREPARATION_ROOM);
    distribution(&mut config, &own, &[b"medium", b"high", b"low"]);
    seed_restart_accounts(&mut world);
    restart(&mut world, config);
    let signed = sign_in(&mut world);
    changed(&change(&mut world, signed, RETURN, HELD, Box::new([model_return()])), HELD + 1);
    resume_host_after_restart(&mut world);
    if world.assigned.is_none() {
        let task = settings_task_document(&mut world, signed, task);
        panic!("the staying task's next run: {:?}, {:?}", task.chip.phase, task.run_wait);
    }
    let assignment = world.assigned.as_ref().expect("the staying task's next run");
    assert_eq!(assignment.task, task);
    assert_eq!(assignment.run.revision, HELD);
    let mut held_low = own.model;
    held_low.effort = Some(b"low".as_slice().into());
    assert_eq!(assignment.run.policy.model, held_low);
    assert_eq!(
        fixtures::live_row(&world, task).llm().expect("stored stock choice").main.unwrap().effort,
        Some(STOCK_LOW)
    );
    // Engine 6 step 3 ends the dead in-process claim at teardown's restart.
    world.broken();
}
