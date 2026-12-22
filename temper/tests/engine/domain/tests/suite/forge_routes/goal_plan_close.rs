//! Close a goal leaving its own plan.
use super::goal_branch::{self, branch_tip};
use super::goal_closer::{closer_row, make_closer, result_words, wait_ended, wait_landing};
use super::goal_closes::park_goal;
use super::goal_landing::{ended, row};
use super::prepared_landing::{self as prepared, next_job};
use super::*;
use temper_engine_domain_world::observed_run::ObservedRun;

const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const GOAL_WORDS: &[u8] = b"Build the feature\n\nKeep these words for the goal.\nDraft: doc/feature.md";
const PLAN: &[u8] = b".goal/plan.md";
const PLAN_CONTENT: &[u8] = b"added"; // goal_delivery::deliver scripts this file content.
const CODE: &[u8] = b"feature.rs";
const ONLY_PLAN: &str = "The landing: none, the goal's branch held only its plan.";
const CLOSER_CALL: u64 = 94;
const REPAIR_CALL: u64 = 95;

fn fixture() -> (World, ObservedRun, Box<[u8]>) {
    let rules = Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]);
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            slots: Some(4),
            tasks: Some(32),
            tree_tasks: Some(64),
            tasks_batch: Some(8),
            task_delegates: Some(16),
            authority_batch: Some(8),
            result_bytes: Some(4096),
            create_branches: true,
            goal_closer: true,
            landing_deployment: Some(rules),
            head_job: true,
            ..StoryLimits::default()
        },
    );
    let mut world = goal_branch::method(world);
    let mut hello = protocol::hello_slots(CHANNEL, 4, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.jobs = Box::new([head()]);
    world.send(hello);
    let intent = goal_branch::goal_request(GOAL_WORDS);
    let goal = super::goal_branch::assigned_goal_with_ownership(&mut world, intent, forge_top::DotGoal::Goal);
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    (world, goal, branch)
}

fn head() -> jig_domain_link::JobBound {
    temper_engine_service_vocabulary::limits::head_bound()
}

fn deliver_plan(world: &mut World, goal: &engine::Assignment, branch: &[u8]) -> u64 {
    let tip = branch_tip(world, branch);
    let plan = super::goal_delivery::deliver(world, goal, tip, PLAN);
    world.until(Until::Ready);
    plan
}

fn assert_kept(world: &mut World, goal: u64, tip: u64, text: &[u8]) {
    let key = Key::Forge(forge_top::Key::KeptDocuments { work: goal });
    for _ in 0..STEPS {
        if let Some(Record::Forge { row }) = world.store.rows.get(&key)
            && let forge_top::Stored::KeptDocuments(plan) = row.as_ref()
            && let forge_top::KeptState::Kept { files, left } = &plan.state
            && plan.commit == translate::commit(tip)
        {
            let [file] = files.as_ref() else { panic!("one kept plan file: {files:?}") };
            assert_eq!((file.name.as_ref(), file.bytes.as_ref(), *left), (b"plan.md".as_slice(), text, 0));
            return;
        }
        world.tick();
    }
    panic!("plan at {tip} was not kept: {:?}", world.store.rows.get(&key));
}

fn prepare_and_land(world: &mut World, task: u64, goal_branch: &[u8], source: u64) -> forge_top::ChangeRow {
    let landing = row(world, task);
    assert_eq!(landing.source.as_deref(), Some(goal_branch));
    let job = next_job(world);
    assert_eq!(job.kind, head().kind);
    let raw::Answer::Tree(files) = world.external(1, raw::Op::Read(raw::Read::Tree { commit: source })) else {
        panic!("source tree")
    };
    let files = files.into_vec().into_iter().filter(|file| !file.path.starts_with(b".goal/")).collect();
    let prepared =
        fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(source), None, files, b"prepared head")
            .expect("scripted job 5 projection");
    world.job_push(CHANNEL, &job, &landing.branch, prepared, 1);
    prepared::ended(world, &job);
    prepared::landed(world, task)
}

fn landing_line(world: &World, closer: u64) -> &str {
    str::from_utf8(result_words(world, closer))
        .expect("report text")
        .lines()
        .find(|line| line.starts_with("The landing:"))
        .expect("landing line")
}

#[test]
fn a_whole_landing_is_remade_when_its_source_gains_a_plan() {
    let (mut world, goal, branch) = fixture();
    let parent = world.run_push_edit(&goal, &branch, CODE, b"implementation", 1);
    let tip = world.worker_commit(parent, PLAN, PLAN_CONTENT);
    // Admit the lease while the designer is running; the forge can apply it
    // after the closer has pinned its comparison.
    assert_eq!(
        world.ask_push(
            (CHANNEL, goal.task, goal.attempt),
            goal.workspace.repositories[0].tag,
            &branch,
            Some(parent),
            tip
        ),
        Some(temper_protocol_worker_wire::v1::Answer::Admitted),
    );
    world.held_comparisons = Some(Vec::new());
    let closer = make_closer(&mut world, &goal, CLOSER_CALL);
    for _ in 0..STEPS {
        if !world.held_comparisons.as_ref().expect("holding comparisons").is_empty() {
            break;
        }
        world.tick();
    }
    let held = world.held_comparisons.take().expect("held comparison");
    assert_eq!(held.len(), 1, "the closer has pinned both tips");
    assert_eq!(
        world.external(2, raw::Op::Git(raw::Git::Push { branch: branch.clone(), commit: tip, expected: Some(parent) })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    super::goal_landing::status(&mut world, tip, raw::Check::Pending);
    for request in held {
        world.out.push(request);
    }
    world.collect();
    let first = wait_landing(&mut world, closer);
    goal_branch::hint_goal_branch(&mut world, &branch);
    wait_ended(&mut world, first);
    assert!(matches!(
        ended(&world, first).expect("held-branch ending").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { .. }))
    ));
    let second = super::goal_closer::next_landing(&mut world, closer, 2);
    // The closer names its next attempt before the forge registers the change.
    assert_eq!(wait_landing(&mut world, closer), second);
    prepare_and_land(&mut world, second, &branch, tip);
    wait_ended(&mut world, closer);
    world.close();
}

#[test]
fn a_landed_prepared_source_needs_no_second_plan_only_landing() {
    let (mut world, goal, branch) = fixture();
    world.run_push_edit(&goal, &branch, CODE, b"implementation", 1);
    let tip = deliver_plan(&mut world, &goal, &branch);
    let closer = make_closer(&mut world, &goal, CLOSER_CALL);
    let landing = wait_landing(&mut world, closer);
    let goal = super::goal_closer::wake_goal(&mut world, goal.task, 104);
    // The coordinator cannot push to g. Start the plan edit while the first
    // landing is live, and deliver it after that landing confirms.
    let (change, producer) = super::goal_closer::new_work(&mut world, &goal, REPAIR_CALL);
    prepare_and_land(&mut world, landing, &branch, tip);
    let updated = b"updated private plan";
    let own = row(&world, change).branch;
    let commit = world.worker_commit(tip, PLAN, updated);
    world.run_push(&producer, &own, commit, 2);
    super::goal_landing::finish_goal_change(&mut world, change, &producer);
    let moved = branch_tip(&mut world, &branch);
    park_goal(&mut world, &goal);
    wait_ended(&mut world, closer);
    assert_eq!(closer_row(&world, closer).expect("closer report row").landing_changes.as_ref(), &[landing]);
    assert_eq!(landing_line(&world, closer), ONLY_PLAN);
    assert_kept(&mut world, goal.task, moved, updated);
    world.close();
}
