//! Close a goal leaving its own plan (temper/docs/design/domain/forge/goal-plan.md, 6).
use super::goal_branch::{self, branch_tip, forge_hold};
use super::goal_closer::{
    add_change, closer_row, finish_close, make_closer, result_words, wait_ended, wait_held, wait_landing,
};
use super::goal_closes::{
    acknowledge_goal_close, awakened, finish_outdated, next_catch_up, park_escalation_reminder, park_goal,
};
use super::goal_landing::{ended, row};
use super::prepared_landing::{self as prepared, next_job};
use super::*;
use skein_forge::api::Read;

const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const GOAL_WORDS: &[u8] = b"Build the feature\n\nKeep these words for the goal.\nDraft: doc/feature.md";
const PLAN: &[u8] = b".goal/plan.md";
const PLAN_CONTENT: &[u8] = b"added"; // goal_delivery::deliver scripts this file content.
const CODE: &[u8] = b"feature.rs";
const ONLY_PLAN: &str = "The landing: none, the goal's branch held only its plan.";
const GOAL_REQUEST: u8 = 92;
const CHANGE_CALL: u64 = 93;
const CLOSER_CALL: u64 = 94;
const REPAIR_CALL: u64 = 95;

fn fixture(jobs: Box<[jig_domain_link::JobBound]>, project_plan: bool) -> (World, engine::Assignment, Box<[u8]>) {
    use temper_engine_service_vocabulary::limits::close_bound;
    let close = jobs.iter().any(|job| job.kind == close_bound().kind);
    let merge = jobs.iter().any(|job| job.kind == protocol::merge_bound().kind);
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
            close_kind: close.then_some(true),
            merge_kind: merge,
            merge_authority: merge,
            landing_deployment: Some(rules),
            head_job: true,
            ..StoryLimits::default()
        },
    );
    let mut world = goal_branch::method(world);
    if project_plan {
        super::goal_landing::project_plan(&mut world);
    }
    let mut hello = protocol::hello_slots(CHANNEL, 4, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.jobs = jobs;
    world.send(hello);
    let intent = goal_branch::goal_request(GOAL_WORDS);
    let goal = if project_plan {
        goal_branch::assign_goal(&mut world, GOAL_REQUEST, intent)
    } else {
        super::goal_branch::assigned_goal_with_ownership(&mut world, intent, forge_top::DotGoal::Goal)
    };
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    (world, goal, branch)
}

fn head() -> jig_domain_link::JobBound {
    temper_engine_service_vocabulary::limits::head_bound()
}

fn close() -> jig_domain_link::JobBound {
    temper_engine_service_vocabulary::limits::close_bound()
}

fn deliver_plan(world: &mut World, goal: &engine::Assignment, branch: &[u8]) -> u64 {
    let tip = branch_tip(world, branch);
    let plan = super::goal_delivery::deliver(world, goal, tip, PLAN);
    world.until(Until::Ready);
    plan
}

fn automatic_closer(world: &mut World, goal: &engine::Assignment) -> u64 {
    park_goal(world, goal);
    for _ in 0..STEPS {
        for record in world.store.rows.values() {
            if let Record::Forge { row } = record
                && let forge_top::Stored::Closer(row) = row.as_ref()
                && row.goal == goal.task
            {
                return row.task;
            }
        }
        world.tick();
    }
    panic!("the goal made no closer");
}

fn file(world: &World, at: u64, path: &[u8]) -> Option<Box<[u8]>> {
    world.fake.object(at).expect("commit tree").tree.get(path).cloned()
}

fn plan_is_on_branch(world: &mut World, branch: &[u8]) {
    let tip = branch_tip(world, branch);
    assert_eq!(file(world, tip, PLAN).as_deref(), Some(PLAN_CONTENT));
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

fn close_job(world: &mut World) -> (u64, host::JobAssignment) {
    let job = next_job(world);
    assert_eq!(job.kind, close().kind);
    let tasks::Party::Task(task) = live_task(world, job.run.raw()).requester else { panic!("job's change") };
    (task, job)
}

fn settle(world: &mut World, branch: &[u8]) -> u64 {
    let (task, job) = close_job(world);
    finish_close(world, task, branch, &job);
    wait_ended(world, task);
    branch_tip(world, branch)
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

fn probed_plans(world: &World) -> Vec<skein_forge::api::Commit> {
    world
        .forge_reads
        .as_ref()
        .expect("recorded reads")
        .iter()
        .filter_map(|(_, read)| match read {
            Read::File { path, head, .. } if path.as_ref() == b".goal" => Some(*head),
            _ => None,
        })
        .collect()
}

fn compared_tips(world: &World, base: u64, tip: u64) -> bool {
    let expected = Read::Compare { before: translate::commit(base), after: translate::commit(tip) };
    world.forge_reads.as_ref().expect("recorded reads").iter().any(|(_, read)| *read == expected)
}

#[test]
fn a_closer_lands_code_and_keeps_the_delivered_plan() {
    let (mut world, goal, branch) = fixture(Box::new([close(), head()]), false);
    let base = branch_tip(&mut world, b"main");
    deliver_plan(&mut world, &goal, &branch);
    add_change(&mut world, &goal, &branch, CHANGE_CALL, CODE, b"Done");
    world.forge_reads = Some(Vec::new());
    let closer = automatic_closer(&mut world, &goal);
    let tip = settle(&mut world, &branch);
    let landing = wait_landing(&mut world, closer);
    assert_eq!(probed_plans(&world), [translate::commit(tip), translate::commit(base)]);
    let row = prepare_and_land(&mut world, landing, &branch, tip);
    let number = row.pull.expect("prepared pull");
    let raw::Answer::Item { item, .. } =
        world.external(1, raw::Op::Read(raw::Read::Item { number, after: 0, since: None }))
    else {
        panic!("landing pull")
    };
    let expected = format!(
        "Build the feature\n\nDraft: doc/feature.md\n\nGoal {}'s plan stays on its record in temper and lands nothing: .goal/plan.md.",
        goal.task
    );
    assert_eq!(row.body.as_ref(), expected.as_bytes());
    assert_eq!(item.body.as_ref(), expected.as_bytes());
    let main = branch_tip(&mut world, b"main");
    assert!(world.fake.object(main).expect("landed tree").tree.iter().all(|(name, _)| !name.starts_with(b".goal/")));
    assert_eq!(file(&world, main, CODE).as_deref(), Some(b"added".as_slice()));
    assert_eq!(file(&world, tip, PLAN).as_deref(), Some(PLAN_CONTENT));
    assert_kept(&mut world, goal.task, tip, PLAN_CONTENT);
    wait_ended(&mut world, goal.task);
    assert!(
        landing_line(&world, closer).starts_with(&format!("The landing: pull request #{number}, merged into main as "))
    );
    world.until(Until::Ready);
    assert!(world.fake.branch(b"org/repo", &branch).is_none(), "the goal releases and deletes g");
    world.close();
}

#[test]
fn a_closer_keeps_a_plan_only_goal_without_landing() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
    let tip = deliver_plan(&mut world, &goal, &branch);
    let closer = automatic_closer(&mut world, &goal);
    wait_ended(&mut world, goal.task);
    assert!(closer_row(&world, closer).expect("closer report row").landing_changes.is_empty());
    assert_eq!(landing_line(&world, closer), ONLY_PLAN);
    assert_kept(&mut world, goal.task, tip, PLAN_CONTENT);
    world.close();
}

#[test]
fn a_project_plan_lands_as_content_without_plan_reads() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), true);
    let base = branch_tip(&mut world, b"main");
    let tip = deliver_plan(&mut world, &goal, &branch);
    world.forge_reads = Some(Vec::new());
    let closer = automatic_closer(&mut world, &goal);
    let landing = wait_landing(&mut world, closer);
    wait_ended(&mut world, goal.task);
    assert_eq!(row(&world, landing).source, None);
    assert_eq!(row(&world, landing).branch, branch);
    let main = branch_tip(&mut world, b"main");
    assert_eq!(file(&world, main, PLAN).as_deref(), Some(PLAN_CONTENT));
    assert_eq!(probed_plans(&world), [] as [skein_forge::api::Commit; 0]);
    assert!(!compared_tips(&world, base, tip));
    world.close();
}

#[test]
fn a_goal_without_a_plan_lands_its_held_branch() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
    let tip = world.run_push_edit(&goal, &branch, CODE, b"implementation", 1);
    let base = branch_tip(&mut world, b"main");
    world.forge_reads = Some(Vec::new());
    let closer = automatic_closer(&mut world, &goal);
    let landing = wait_landing(&mut world, closer);
    wait_ended(&mut world, goal.task);
    assert_eq!(row(&world, landing).branch, branch);
    assert_eq!(row(&world, landing).source, None);
    assert!(probed_plans(&world).starts_with(&[translate::commit(tip), translate::commit(base)]));
    assert!(compared_tips(&world, base, tip), "the closer read what the goal would land despite its empty listings");
    world.close();
}

#[test]
fn the_closer_prepares_a_goal_owned_source_with_goal_words() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
    deliver_plan(&mut world, &goal, &branch);
    add_change(&mut world, &goal, &branch, CHANGE_CALL, CODE, b"Done");
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    let change = live_task(&world, landing);
    assert!(change.spec.words.starts_with(b"Build the feature\n\nDraft: doc/feature.md"));
    assert_eq!(row(&world, change.number).source.as_deref(), Some(branch.as_ref()));
    assert_eq!(forge_hold(&world, &branch).expect("held g").task, goal.task);
    world.close();
}

#[test]
fn a_catch_up_recloses_without_removing_the_plan() {
    let (mut world, goal, branch) = fixture(Box::new([protocol::merge_bound(), close(), head()]), false);
    deliver_plan(&mut world, &goal, &branch);
    let main = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"main.rs", b"new main", 1)
        .expect("main advances while the goal is open");
    let closer = automatic_closer(&mut world, &goal);
    let (first, job) = close_job(&mut world);
    finish_outdated(&mut world, first, &job);
    let (catch_up, job) = next_catch_up(&mut world, goal.task, closer, &branch, main);
    let source = branch_tip(&mut world, &branch);
    let mut tree = world.fake.object(main).expect("main tree").tree.clone();
    tree.insert(PLAN.into(), PLAN_CONTENT.into()).expect("room for the plan");
    super::merge_job::push_merge_tree(
        &mut world,
        super::merge_job::Writer::Job(CHANNEL, &job),
        source,
        main,
        tree.iter().map(|(path, content)| raw::File { path: path.clone(), content: content.clone() }).collect(),
    );
    super::catch_up::finish_job(&mut world, &job, br#"{"left":[]}"#);
    wait_ended(&mut world, catch_up);
    plan_is_on_branch(&mut world, &branch);
    let tip = settle(&mut world, &branch);
    let landing = wait_landing(&mut world, closer);
    prepare_and_land(&mut world, landing, &branch, tip);
    assert_eq!(file(&world, tip, PLAN).as_deref(), Some(PLAN_CONTENT));
    wait_ended(&mut world, goal.task);
    world.close();
}

#[test]
fn a_repair_reopens_a_refused_close_without_removing_the_plan() {
    use super::close_change::{CLOSE_FAILURE, finish_with, refusal_with};
    let (mut world, goal, branch) = fixture(Box::new([close(), head()]), false);
    let tip = deliver_plan(&mut world, &goal, &branch);
    let closer = automatic_closer(&mut world, &goal);
    let (first, job) = close_job(&mut world);
    let result = refusal_with(translate::commit(tip), None, &[CLOSE_FAILURE], 0);
    finish_with(&mut world, &job, &result);
    wait_held(&mut world, first, goal.task);
    let goal = awakened(&mut world, goal.task);
    let (repair, producer) = super::goal_landing::producing_into_goal(&mut world, &goal, &branch, REPAIR_CALL, CODE);
    let reminded = park_escalation_reminder(&mut world, &goal, first);
    super::goal_landing::finish_goal_change(&mut world, repair, &producer);
    // The successful repair can wake the goal before the replacement's batch.
    if let Some(resumed) =
        world.assigned.iter().rev().find(|run| run.task == goal.task && run.attempt > reminded).cloned()
    {
        park_goal(&mut world, &resumed);
    }
    plan_is_on_branch(&mut world, &branch);
    let tip = settle(&mut world, &branch);
    let landing = wait_landing(&mut world, closer);
    prepare_and_land(&mut world, landing, &branch, tip);
    assert_eq!(file(&world, tip, PLAN).as_deref(), Some(PLAN_CONTENT));
    let closer_row = closer_row(&world, closer).expect("closer steps");
    assert_eq!(closer_row.superseded.as_ref(), &[first]);
    assert_eq!(row(&world, repair).base, branch);
    wait_ended(&mut world, closer);
    acknowledge_goal_close(&mut world, goal.task);
    world.close();
}

#[test]
fn a_whole_landing_is_remade_when_its_source_gains_a_plan() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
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
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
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

#[test]
fn a_squashs_merge_proves_coverage_of_its_prepared_source() {
    let (mut world, goal, branch) = fixture(Box::new([head()]), false);
    world.run_push_edit(&goal, &branch, CODE, b"implementation", 1);
    let tip = deliver_plan(&mut world, &goal, &branch);
    // Put the admitted prepared change on record before the goal asks to close.
    let landing = prepared::made(&mut world, &goal, &branch, None);
    prepare_and_land(&mut world, landing, &branch, tip);
    wait_ended(&mut world, landing);
    let merge = branch_tip(&mut world, b"main");
    assert!(!world.fake.is_ancestor(tip, merge), "the fake's style is squash");
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"main.rs", b"new main", 1)
        .expect("main advances past the recorded merge");
    world.forge_reads = Some(Vec::new());
    // A manual closer leaves the goal's run open; main's newer commit is
    // not an independent resume condition for the goal.
    let closer = make_closer(&mut world, &goal, CLOSER_CALL);
    wait_ended(&mut world, closer);
    assert!(closer_row(&world, closer).expect("closer report row").landing_changes.is_empty());
    assert_eq!(landing_line(&world, closer), "The landing: none, its base already held the goal's branch.");
    assert!(world.forge_reads.as_ref().expect("recorded reads").iter().any(|(_, read)| *read
        == Read::Commits { before: translate::commit(base), after: translate::commit(merge), page: 1 }));
    world.close();
}
