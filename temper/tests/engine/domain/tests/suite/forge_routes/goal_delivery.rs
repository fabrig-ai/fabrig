//! A goal writes design straight to g while changes land beside it.
use super::goal_branch::branch_tip;
use super::goal_landing::{ended, finish_run, row, status};
use super::*;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_world::observed_run::ObservedRun;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000; // The forge world's bound for a full landing and hold release.
const WORKER_SLOTS: u32 = 3; // Room for the goal, a sibling producer and an early producer.
const RESULT_BYTES: u32 = 224; // Three results, a landing subscription and 128 bytes of core news fit 1024 bytes.
const GOAL_REQUEST: u8 = 92;
const DELIVERY_CALL: u64 = 94;
const DEPENDENT_CALL: u64 = 95;

pub(super) fn delivery_landing_rule() -> engine::LandingRule {
    engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
            last: authority::Last::Open(b"temper".as_slice().into()),
        },
        ci: true,
        // Child changes merge beside the goal's design writer.
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }
}

fn running_goal() -> (World, ObservedRun, Box<[u8]>) {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(WORKER_SLOTS),
            result_bytes: Some(RESULT_BYTES),
            ..StoryLimits::default()
        }),
    )
    .with_landing_deployment(Box::new([delivery_landing_rule()]));
    let mut world = goal_branch::method(world);
    world.send(protocol::hello_slots(CHANNEL, WORKER_SLOTS, Box::new([])));
    let goal =
        goal_branch::assign_goal(&mut world, GOAL_REQUEST, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    (world, goal, branch)
}

fn await_end(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if ended(world, task).is_some() {
            return;
        }
    }
    panic!("task {task} ended")
}

fn change_keys(world: &World) -> Vec<Key> {
    world.store.rows.keys().filter(|key| matches!(key, Key::Forge(forge_top::Key::ChangeHot(_)))).cloned().collect()
}

fn assert_ended_design_refused(world: &mut World, goal: &engine::Assignment, design: u64, words: &str) {
    let assigned = world.assigned.len();
    let made = live_task(world, goal.task).made;
    let changes = change_keys(world);
    let input = serde_json::json!({"words": words, "landing": "goal", "after": [design]}).to_string();
    let answer = mine(world, goal, DEPENDENT_CALL, input.as_bytes());
    let engine::CallAnswer::DelegationRefused(problem) = answer else { panic!("ended dependency refused: {answer:?}") };
    assert_eq!(problem.why, tasks::Refusal::Dependencies);
    assert_eq!(live_task(world, goal.task).made, made, "refusal creates no task");
    assert_eq!(change_keys(world), changes, "refusal creates no change");
    assert_eq!(world.assigned.len(), assigned, "refusal starts no producer");
}

fn pending_design_delivery(world: &mut World, goal: &engine::Assignment, branch: &[u8]) -> (u64, u64, u64) {
    let base = branch_tip(world, branch);
    let assigned = world.assigned.len();
    let answer = mine(world, goal, DELIVERY_CALL, br#"{"words":"Write the design","landing":"goal"}"#);
    let engine::CallAnswer::Delegated(made) = answer else { panic!("design change: {answer:?}") };
    let design = made[0].task;
    let producer = reviews::next_assignment(world, assigned);
    let head = early_start::push(world, &producer, base, b"docs/design/input.md");
    status(world, head, raw::Check::Pending);
    early_start::finish(world, &producer, b"Write design");
    (base, head, design)
}

#[test]
fn a_design_first_recipe_cites_landed_design_without_an_ended_dependency() {
    let (mut world, goal, branch) = running_goal();
    let (_, design_head, design) = pending_design_delivery(&mut world, &goal, &branch);
    land_delivery(&mut world, design, design_head);
    assert!(matches!(ended(&world, design).expect("design ended").phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert_file(&mut world, &branch, b"docs/design/input.md");
    read_news(&mut world, &goal);

    coding_from_landed_design(world, &goal, &branch, design);
}

fn coding_from_landed_design(mut world: World, goal: &engine::Assignment, branch: &[u8], design: u64) {
    let words = "Implement docs/design/input.md, section 1, landed into g";
    assert_ended_design_refused(&mut world, goal, design, words);
    let assigned = world.assigned.len();
    let input = serde_json::json!({"words": words, "landing": "goal"}).to_string();
    let answer = mine(&mut world, goal, DEPENDENT_CALL + 1, input.as_bytes());
    let engine::CallAnswer::Delegated(made) = answer else { panic!("citing change admitted: {answer:?}") };
    let coding = made[0].task;
    assert!(live_task(&world, coding).dependencies.is_empty());
    let producer = reviews::next_assignment(&mut world, assigned);
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(coding));
    assert_eq!(producer.workspace.repositories[0].start, engine::ForgeStart::Base(branch.into()));
    let start = branch_tip(&mut world, branch);
    assert_file(&mut world, branch, b"docs/design/input.md");
    let head = early_start::push(&mut world, &producer, start, b"implementation");
    world.tick();
    status(&mut world, head, raw::Check::Passed);
    finish_run(
        &mut world,
        &producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Implement the landed design".as_slice().into()),
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"pushed".as_slice().into(),
        },
    );
    land_delivery(&mut world, coding, head);
    assert_file(&mut world, branch, b"docs/design/input.md");
    assert_file(&mut world, branch, b"implementation");
    early_start::stop(&mut world, goal);
}

fn read_news(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
}

fn mine(world: &mut World, run: &engine::Assignment, number: u64, input: &[u8]) -> engine::CallAnswer {
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded change input");
    let temper_engine_smith::Decoded::Call(call) = temper_engine_smith::call(
        smith_domain_run::CallName { activation: run.attempt, completion: 1, position: 1 },
        b"change",
        &input,
    )
    .expect("change decodes") else {
        panic!("change call")
    };
    world.scripted_call(run, number, call.tool)
}

pub(super) fn deliver(world: &mut World, run: &engine::Assignment, base: u64, file: &[u8]) -> u64 {
    let head = early_start::push(world, run, base, file);
    world.tick();
    status(world, head, raw::Check::Pending);
    early_start::observe_push(world, run);
    head
}

fn land_delivery(world: &mut World, change: u64, head: u64) {
    status(world, head, raw::Check::Passed);
    await_end(world, change);
    assert!(matches!(row(world, change).change.state, State::Landed { .. }), "{:?}", row(world, change));
    assert_eq!(row(world, change).change.last_head, Some(translate::commit(head)));
    world.until(Until::Ready);
}

fn assert_file(world: &mut World, branch: &[u8], file: &[u8]) {
    let tip = branch_tip(world, branch);
    assert_eq!(
        world.fake.object(tip).expect("branch tip").tree.get(file).map(AsRef::as_ref),
        Some(b"added".as_slice())
    );
}
