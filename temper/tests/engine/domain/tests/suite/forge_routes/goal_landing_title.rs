//! A goal's landing keeps its words' first line, its branch and its questions' route up. The pull's title is told
//! by the kit's `a_goals_landing_pull_is_titled_by_its_first_line`.
use super::*;

const CHILD_CALL: u64 = 94;
const STEPS: u32 = 1000; // The forge world's bound for opening a landing.
const SPEC_BYTES: u32 = 1024; // Holds the longest words, their title parameter, and branch names.
const GOAL_REQUEST: u8 = 92;

fn landing_world(words: &[u8]) -> (World, engine::Assignment, Box<[u8]>) {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { spec_bytes: Some(SPEC_BYTES), ..StoryLimits::default() }),
    );
    let mut world = goal_branch::method(world);
    super::goal_landing::project_plan(&mut world);
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let goal = goal_branch::assign_goal(&mut world, GOAL_REQUEST, goal_branch::goal_request(words));
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    (world, goal, branch)
}

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

#[test]
fn a_goals_landing_keeps_its_branch_title_and_questions_up() {
    let (mut world, goal, branch) = landing_world(b"Land the goal\r\nWhat it built: ...");
    let head = super::goal_landing::land_into_goal(&mut world, &goal, &branch, CHILD_CALL, b"feature.rs");
    super::goal_landing::status(&mut world, head, raw::Check::Pending);
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    assert_closer_landing(&world, &goal, landing, &branch, b"Land the goal");
    assert_eq!(change_row(&world, landing).questions.route, temper_engine_domain_forge_change::Route::Up);
    world.close();
}

fn assert_closer_landing(world: &World, goal: &engine::Assignment, landing: u64, branch: &[u8], words: &[u8]) {
    let closer = live_task(world, goal.task).closer.expect("linked closer");
    assert_eq!(super::goal_closer::closer_row(world, closer).expect("closer row").landing_changes.as_ref(), &[landing]);
    let task = live_task(world, landing);
    assert_eq!(task.requester, tasks::Party::Task(closer));
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let recipe = core.work(goal.task).expect("retained goal way").named(b"goal").expect("goal recipe");
    let text = recipe
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name, value } if *name == engine::ways::RECIPE_CHANGE => Some(value.clone()),
            _ => None,
        })
        .expect("held landing rule");
    for parameter in [
        tasks::Parameter::Resource {
            name: 1,
            connector: 0,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        },
        tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
        tasks::Parameter::Bytes { name: 3, value: branch.into() },
        tasks::Parameter::Bytes { name: forge_top::WAY_CHANGE, value: text },
    ] {
        assert!(task.spec.parameters.contains(&parameter), "retained landing parameter {parameter:?}");
    }
    assert_eq!(task.spec.words.as_ref(), words);
}
