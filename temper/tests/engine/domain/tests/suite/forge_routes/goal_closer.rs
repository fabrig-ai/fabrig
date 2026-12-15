//! Goal closer procedure stories (temper/docs/design/domain/forge/branches-closer.md, 1).
use super::goal_branch::{self, branch_tip, forge_hold};
use super::goal_landing::{ended, finish_run, mine, row, status};
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_closer as closer;

#[path = "closer_questions.rs"]
mod questions;

const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const GOAL_WORDS: &[u8] = b"TITLE\n\nBuild PATH.\nDraft: PATH";

pub(super) fn goal_world(close: bool, branch: bool) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_in(close, branch, None, false)
}
fn goal_world_in(
    close: bool,
    branch: bool,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    main_ci: bool,
) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_ci(close, branch, tier, main_ci, true, STEPS, None)
}
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "stories vary the close job, goal branch, landing rule and CI silence independently"
)]
fn goal_world_with_ci(
    close: bool,
    branch: bool,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    main_ci: bool,
    silent_ci: bool,
    passes: u32,
    commits: Option<u32>,
) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_updates(
        CloseKind::fixture(close),
        branch,
        tier,
        main_ci,
        silent_ci,
        passes,
        commits,
        false,
        None,
        1,
    )
}

#[derive(Clone, Copy)]
enum CloseKind {
    Undeclared,
    Declared,
}

impl CloseKind {
    fn fixture(close: bool) -> Self {
        if close { Self::Declared } else { Self::Undeclared }
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    reason = "the update stories reuse the closer fixture with independent containment and read timing"
)]
fn goal_world_with_updates(
    close: CloseKind,
    branch: bool,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    main_ci: bool,
    silent_ci: bool,
    passes: u32,
    commits: Option<u32>,
    up_to_date: bool,
    stall: Option<Duration>,
    attempts: u8,
) -> (World, engine::Assignment, Box<[u8]>) {
    let mut world = prepared_world(close, tier, main_ci, silent_ci, passes, commits, up_to_date, stall, attempts);
    let (goal, branch) = start_goal_in(&mut world, 92, branch, GOAL_WORDS);
    (world, goal, branch)
}

#[expect(
    clippy::too_many_arguments,
    reason = "these stories share setup while varying close, CI and landing rules independently"
)]
fn prepared_world(
    close: CloseKind,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    main_ci: bool,
    silent_ci: bool,
    passes: u32,
    commits: Option<u32>,
    up_to_date: bool,
    stall: Option<Duration>,
    attempts: u8,
) -> World {
    prepared_world_with_method(
        close,
        tier,
        main_ci,
        silent_ci,
        passes,
        commits,
        up_to_date,
        stall,
        attempts,
        goal_branch::method,
    )
}

#[expect(clippy::too_many_arguments, reason = "the cases choose the recipes as well as close, CI and landing rules")]
fn prepared_world_with_method(
    close: CloseKind,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    main_ci: bool,
    silent_ci: bool,
    passes: u32,
    commits: Option<u32>,
    up_to_date: bool,
    stall: Option<Duration>,
    attempts: u8,
    method: fn(World) -> World,
) -> World {
    let landing_rules = Box::new([
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: Box::new([
                    b"forge".as_slice().into(),
                    b"forge.example".as_slice().into(),
                    b"org".as_slice().into(),
                    b"repo".as_slice().into(),
                    b"branch".as_slice().into(),
                ]),
                last: authority::Last::Exact(b"main".as_slice().into()),
            },
            ci: main_ci,
            up_to_date,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: Box::new([
                    b"forge".as_slice().into(),
                    b"forge.example".as_slice().into(),
                    b"org".as_slice().into(),
                    b"repo".as_slice().into(),
                    b"branch".as_slice().into(),
                ]),
                last: authority::Last::Open(b"temper".as_slice().into()),
            },
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
    ]);
    let mut world = World::configured_limits(
        true,
        true,
        silent_ci,
        passes,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            inbox_messages: Some(16),
            inbox_bytes: Some(16_384),
            tier,
            slots: Some(4),
            tasks: Some(32),
            tree_tasks: Some(64),
            task_delegates: Some(16),
            authority_batch: Some(8),
            tasks_batch: Some(8),
            result_bytes: Some(4096),
            forge_commits: commits,
            stall,
            close_kind: match close {
                CloseKind::Undeclared => None,
                CloseKind::Declared => Some(true),
            },
            goal_closer: true,
            landing_attempts: Some(attempts),
            landing_deployment: Some(landing_rules),
            forge_rows: commits.map(|_| 8),
            ..StoryLimits::default()
        },
    );
    if stall.is_some() {
        world.tick_interval = Duration::from_millis(10);
    }
    let mut world = method(world);
    // The far-diverged containment story uses the project-plan path,
    // which still needs no comparison even when ancestry is paginated.
    if commits.is_some() {
        super::goal_landing::project_plan(&mut world);
    }
    let mut event = protocol::hello_slots(CHANNEL, 4, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.jobs = Box::new([jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(forge_top::CLOSE_KIND),
        spec: 16_384,
        result: 512,
        deadline: Duration::from_secs(86_400),
    }]);
    world.send(event);
    world
}

pub(super) fn start_goal_in(world: &mut World, key: u8, branch: bool, words: &[u8]) -> (engine::Assignment, Box<[u8]>) {
    assert!(branch, "the closer's goal holds its branch");
    let goal = goal_branch::assign_goal(world, key, goal_branch::goal_request(words));
    world.until(Until::Ready);
    let branch = goal_branch::goal_branch(goal.task);
    (goal, branch)
}

pub(super) fn goal_world_with_findings(close: bool) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_finding_tier(close, None)
}

pub(super) fn goal_world_with_finding_tier(
    close: bool,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
) -> (World, engine::Assignment, Box<[u8]>) {
    finding_world(close, tier, false, method_with_findings)
}

pub(super) fn goal_world_with_checked_findings() -> (World, engine::Assignment, Box<[u8]>) {
    finding_world(false, None, true, |world| {
        let mut world = method_with_findings(world);
        super::goal_landing::project_plan(&mut world);
        world
    })
}

fn finding_world(
    close: bool,
    tier: Option<temper_engine_domain_world::tier_runs::Tier>,
    silent_ci: bool,
    method: fn(World) -> World,
) -> (World, engine::Assignment, Box<[u8]>) {
    let mut world = prepared_world_with_method(
        CloseKind::fixture(close),
        tier,
        silent_ci,
        true,
        STEPS,
        None,
        false,
        None,
        1,
        method,
    );
    let (goal, branch) = start_goal_in(&mut world, 92, true, GOAL_WORDS);
    (world, goal, branch)
}

fn method_with_findings(mut world: World) -> World {
    // The routed finding still adds a required Holdings section.
    world.env.limits.brief.sections += 1;
    world.env.limits.people.requests = 16;
    let client = world.env.limits.forge.client;
    goal_branch::method(world.with_forge_client(client))
}

pub(super) fn goal_world_for_words(
    words: &[u8],
    tier: temper_engine_domain_world::tier_runs::Tier,
) -> (World, engine::Assignment, Box<[u8]>) {
    let mut world = prepared_world(CloseKind::Undeclared, Some(tier), false, true, STEPS, None, false, None, 1);
    let (goal, branch) = start_goal_in(&mut world, 92, true, words);
    (world, goal, branch)
}

pub(super) fn make_closer(world: &mut World, goal: &engine::Assignment, _call: u64) -> u64 {
    // Parking a held goal asks jig to start its declared closer. A run cannot
    // delegate an arbitrary procedure in a way.
    super::goal_closes::park_goal(world, goal);
    super::goal_closes::closer_of(world, goal.task)
}
/// A held goal's whole landing is made by its declared closer.
pub(super) fn start_landing(world: &mut World, goal: &engine::Assignment) -> u64 {
    super::goal_closes::park_goal(world, goal);
    let closer = super::goal_closes::closer_of(world, goal.task);
    wait_landing(world, closer)
}

/// Continue a story in which the goal acts while its closer awaits a landing.
pub(super) fn wake_goal(world: &mut World, goal: u64, key: u8) -> engine::Assignment {
    let answer = super::milestones::ask(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            people::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: goal,
                words: b"Continue working while the landing waits.".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    assert!(matches!(answer, people::Outcome::Said { task, .. } if task == goal));
    for _ in 0..STEPS {
        if let Some(assignment) = current_goal(world, goal) {
            let run = live_task(world, goal).run().expect("hosted goal");
            assert!(run.reasons.contains(tasks::Reasons::WORDS));
            return assignment;
        }
        world.tick();
    }
    panic!("the parked goal did not wake for words");
}

pub(super) fn current_goal(world: &World, goal: u64) -> Option<engine::Assignment> {
    let tasks::Phase::Active(tasks::Active::Running { attempt }) = live_task(world, goal).phase else { return None };
    world.assigned.iter().rev().find(|assigned| assigned.task == goal && assigned.attempt == attempt).cloned()
}

pub(super) fn controlling_goal(world: &mut World, goal: &engine::Assignment) -> engine::Assignment {
    world.until(Until::Ready);
    current_goal(world, goal.task).unwrap_or_else(|| wake_goal(world, goal.task, 230))
}

fn goal_control(world: &mut World, goal: &engine::Assignment, call: u64, tool: engine::Tool) -> engine::CallAnswer {
    let run = controlling_goal(world, goal);
    world.scripted_call(&run, call, tool)
}

pub(super) fn closer_row(world: &World, task: u64) -> Option<&forge_top::CloserRow> {
    match world.store.rows.get(&Key::Forge(forge_top::Key::Closer(task))) {
        Some(Record::Forge { row }) => match row.as_ref() {
            forge_top::Stored::Closer(row) => Some(row),
            _ => panic!("closer row"),
        },
        _ => None,
    }
}
pub(super) fn wait_ended(world: &mut World, task: u64) {
    wait_ended_with_peer(world, task, |_| {});
}

pub(super) fn wait_ended_with_landing_ci(world: &mut World, task: u64, landing: u64) {
    let mut passed = None;
    wait_ended_with_peer(world, task, |world| {
        let row = row(world, landing);
        if let Some((head, _)) = goal_landing::landing_ci_state(&row)
            && passed != Some(head)
        {
            goal_landing::pass_landing_ci(world, &row, head);
            passed = Some(head);
        }
    });
    assert!(passed.is_some(), "CI passed for the observed landing head");
}

fn wait_ended_with_peer(world: &mut World, task: u64, mut peer: impl FnMut(&mut World)) {
    for _ in 0..4000 {
        if ended(world, task).is_some() {
            return;
        }
        peer(world);
        world.tick();
    }
    panic!(
        "task {task} did not end; closer {:?}; errors {:?}; phase {:?}; change {:?}",
        closer_row(world, task),
        world.call_errors,
        live_task(world, task).phase,
        world.store.change(task).map(|row| row.change.state),
    )
}
pub(super) fn result_words(world: &World, task: u64) -> &[u8] {
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) =
        &ended(world, task).expect("closer ended").phase
    else {
        panic!("closer report")
    };
    words
}
pub(super) fn add_change(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    title: &[u8],
    report: &[u8],
) -> u64 {
    let assigned = world.assigned.len();
    let answer = mine(world, goal, call, br#"{"words":"Add to the goal"}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else {
        panic!("change admitted: {answer:?}; errors {:?}", world.call_errors)
    };
    let task = made[0].task;
    let producer = reviews::next_assignment(world, assigned);
    produce(world, task, branch, &producer, title, report);

    task
}
pub(super) fn close_job(world: &mut World) -> host::JobAssignment {
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            return world.jobs.remove(0);
        }
        world.tick();
    }
    panic!("close job was not assigned; errors {:?}", world.call_errors)
}
pub(super) fn finish_close(world: &mut World, task: u64, branch: &[u8], job: &host::JobAssignment) {
    let own = row(world, task).branch.clone();
    let tip = branch_tip(world, branch);
    assert!(world.fake.branch(b"org/repo", &own).is_none(), "new status branch");
    let commit = world.worker_commit(tip, b"status", &job.run.raw().to_be_bytes());
    world.job_push(CHANNEL, job, &own, commit, 2);
    let event = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished {
            result: br#"{"settled":["status"]}"#.as_slice().into(),
            work: host::Work { left: None, saved: None },
        },
    );
    world.send(event);
}
pub(super) fn wait_landing(world: &mut World, closer: u64) -> u64 {
    for _ in 0..STEPS {
        if let Some(task) = closer_row(world, closer).and_then(|row| row.closer.landing)
            && world.store.rows.contains_key(&Key::Forge(forge_top::Key::ChangeHot(task)))
        {
            return task;
        }
        world.tick();
    }
    panic!(
        "landing not made; closer {:?}; phase {:?}; inbox {:?}",
        closer_row(world, closer),
        live_task(world, closer).phase,
        live_task(world, closer).inbox.iter().map(|w| (&w.kind, core::str::from_utf8(&w.words))).collect::<Vec<_>>()
    )
}

pub(super) fn producer_for(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..STEPS {
        let child = row(world, task).delegate.map(|(child, _)| child);
        if let Some(run) = world.assigned.iter().find(|run| Some(run.task) == child) {
            return run.clone();
        }
        world.tick();
    }
    panic!("producer for {task}: {:?}; {:?}", row(world, task).change.state, live_task(world, task).phase)
}
fn assigned(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("assignment for {task}")
}
pub(super) fn produce(
    world: &mut World,
    task: u64,
    branch: &[u8],
    producer: &engine::Assignment,
    title: &[u8],
    report: &[u8],
) {
    produce_with_status(world, task, branch, producer, title, report, Some(raw::Check::Passed));
}
fn produce_with_status(
    world: &mut World,
    task: u64,
    branch: &[u8],
    producer: &engine::Assignment,
    title: &[u8],
    report: &[u8],
    check: Option<raw::Check>,
) {
    let own = row(world, task).branch.clone();
    let tip = branch_tip(world, branch);
    assert!(world.fake.branch(b"org/repo", &own).is_none(), "new change branch");
    let contents = if title == b"failures" { temper_engine_domain_world::tier_runs::FAILURES } else { b"added" };
    let head = world.worker_commit(tip, title, contents);
    world.run_push(producer, &own, head, 1);
    if let Some(check) = check {
        status(world, head, check);
    }
    finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(title.into()),
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: report.into(),
        },
    );
    wait_ended(world, task);
}
fn recipe_start(recipe: &[u8], words: &[u8]) -> engine::StartCall {
    let mut call = engine::ChangeCall::words(words.into(), None);
    call.recipe = Some(recipe.into());
    engine::StartCall { wake_mark: false, call, advisor: None, agree: None }
}

fn numbered_history(world: &mut World, goal: &engine::Assignment, branch: &[u8]) {
    // Reserve the earlier tree tasks so the history's task numbers are 9, 10 and 12.
    for call in 200..208 {
        let answer = world.scripted_call(
            goal,
            call,
            engine::Tool::Start { batch: Box::new([recipe_start(b"report", b"Earlier work")]) },
        );
        let engine::CallAnswer::Delegated(made) = answer else { panic!("earlier work admitted: {answer:?}") };
        let task = made[0].task;
        assert!(task <= 8);
        let run = assigned(world, task);
        finish_run(world, &run, tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() });
        wait_ended(world, task);
        if task == 8 {
            break;
        }
    }
    let answer = world.scripted_call(
        goal,
        300,
        engine::Tool::Start {
            batch: Box::new([
                recipe_start(b"change", b"First"),
                recipe_start(b"change", b"Cancelled"),
                recipe_start(b"report", b"Unrelated report"),
                recipe_start(b"change", b"Last"),
            ]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("history batch: {answer:?}") };
    assert_eq!(made.iter().map(|task| task.task).collect::<Vec<_>>(), [9, 10, 11, 12]);
    let report = assigned(world, 11);
    finish_run(world, &report, tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() });
    let first = producer_for(world, 9);
    produce(world, 9, branch, &first, b"First", b"Implemented.\n\n## Left:\nOne item\n# Checks\npassed");
    let cancelled = producer_for(world, 10);
    let answer = world.scripted_call(
        goal,
        301,
        engine::Tool::Cancel { target: 10, reason: b"drop this change".as_slice().into() },
    );
    assert!(matches!(answer, engine::CallAnswer::Controlled), "{answer:?}");
    finish_run(
        world,
        &cancelled,
        tasks::TaskResult::NoChange { raised: Box::new([]), words: b"cancelled".as_slice().into() },
    );
    wait_ended(world, 10);
    let last = producer_for(world, 12);
    produce(world, 12, branch, &last, b"Last", b"No left section");
}

#[test]
fn a_closer_and_its_goal_end_at_the_landing_without_a_tier_verdict() {
    let report = report_at_landing(tasks::End::Parked);
    assert!(!report.contains("The goal's finish:"), "{report}");
}

#[test]
fn a_finished_goal_closes_lands_and_reports_its_finish() {
    let report = report_at_landing(tasks::End::Finished {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Delivered one file.".as_slice().into() },
        cancel_delegates: false,
    });
    assert!(report.ends_with("The goal's finish:\n  Delivered one file.\n"), "{report}");
}

fn report_at_landing(end: tasks::End) -> String {
    use temper_engine_domain_world::tier_runs;
    let options = tier_runs::Tier { wait: change::Wait::Landed, ..tier_runs::Tier::default() };
    let (mut world, goal, branch) = goal_world_in(true, true, Some(options), false);
    add_change(&mut world, &goal, &branch, 93, b"source", b"implemented");
    let event = world.protocol.answer(CHANNEL, goal.task, goal.attempt, 0, end, engine::Parts::none());
    world.send(event);
    tier_runs::until(&mut world, tier_runs::LANDING_TICKS, "goal made its closer", |world| {
        live_task(world, goal.task).closer.is_some()
    });
    let closer = live_task(&world, goal.task).closer.expect("goal made its closer");
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    finish_close(&mut world, close, &branch, &job);
    wait_ended(&mut world, close);
    assert!(matches!(row(&world, close).change.state, change::State::Landed { .. } | change::State::Cleared { .. }));
    let tip = branch_tip(&mut world, &branch);
    status(&mut world, tip, raw::Check::Passed);
    let landing = wait_landing(&mut world, closer);
    tier_runs::until(&mut world, tier_runs::LANDING_TICKS, "goal ends at its landing", |world| {
        ended(world, goal.task).is_some()
    });
    let change::State::Landed { merge, .. } = row(&world, landing).change.state else {
        panic!("landed, not verifying")
    };
    assert!(tiers::result(&world, landing).contains("Ended at landing; after landing judges it later."));
    assert!(closer_row(&world, closer).expect("closer row").done);
    assert_eq!(result_words(&world, closer), result_words(&world, goal.task));
    let report = String::from_utf8(result_words(&world, goal.task).to_vec()).expect("goal report UTF-8");
    let commit = forge_top::commit_text(&merge);
    assert!(report.contains(std::str::from_utf8(&commit).expect("merge commit UTF-8")), "{report}");
    assert_eq!(tier_runs::tier(&world).record.sequence, 0, "no tier verdict before goal completion");
    assert!(!tiers::result(&world, close).contains("Ended at landing;"), "no tier follows the close change's base");
    report
}

#[test]
fn a_closer_closes_lands_and_reports() {
    let mut world = prepared_world_with_method(
        CloseKind::Declared,
        Some(temper_engine_domain_world::tier_runs::Tier::default()),
        false,
        true,
        STEPS,
        None,
        false,
        None,
        1,
        goal_branch::method_with_report,
    );
    let (goal, branch) = start_goal_in(&mut world, 92, true, GOAL_WORDS);
    numbered_history(&mut world, &goal, &branch);
    let closer = make_closer(&mut world, &goal, 400);
    let job = close_job(&mut world);
    let close = live_task(&world, job.run.raw()).requester;
    let tasks::Party::Task(close) = close else { panic!("job's close change") };
    let expected = format!(
        "{{\"version\":1,\"goal\":{},\"changes\":[{{\"task\":9,\"landed\":true}},{{\"task\":10,\"landed\":false}},{{\"task\":12,\"landed\":true}}]}}",
        goal.task
    );
    assert_eq!(row(&world, close).close.as_deref(), Some(expected.as_bytes()));
    finish_close(&mut world, close, &branch, &job);
    wait_ended(&mut world, close);
    let tip = branch_tip(&mut world, &branch);
    status(&mut world, tip, raw::Check::Passed);
    let landing = wait_landing(&mut world, closer);
    assert_eq!(row(&world, landing).branch, branch);
    assert_eq!(row(&world, landing).base.as_ref(), b"main");
    assert_eq!(row(&world, landing).body.as_ref(), b"TITLE\n\nDraft: PATH");
    assert_eq!(row(&world, landing).title.as_ref(), b"TITLE");
    assert_eq!(forge_hold(&world, &branch).expect("goal holds g").task, goal.task);
    assert!(live_task(&world, closer).holdings.is_empty());
    assert!(live_task(&world, landing).holdings.is_empty());
    assert_eq!(row(&world, landing).delegate, None);
    wait_ended(&mut world, closer);
    assert!(closer_row(&world, closer).expect("closer retained").done);
    let change::State::Cleared { merge } = row(&world, landing).change.state else { panic!("landing cleared") };
    let landed = [9, 12, close].map(|task| {
        let change = row(&world, task);
        closer::Landed {
            task,
            title: change.title.clone(),
            pull: change.pull.expect("landed pull"),
            branch: branch.clone(),
            left: if task == 9 { Some(b"## Left:\nOne item".as_slice().into()) } else { None },
        }
    });
    let expected = closer::Report {
        concluded: None,
        goal: goal.task,
        title: b"TITLE".as_slice().into(),
        landed: landed.into(),
        unlanded: Box::new([closer::Unlanded {
            task: 10,
            title: b"Cancelled".as_slice().into(),
            why: closer::Why::Cancelled,
        }]),
        goal_asked: None,
        goal_left: None,
        landing: closer::Landing::Landed {
            pull: row(&world, landing).pull.expect("landing pull"),
            base: b"main".as_slice().into(),
            commit: forge_top::commit_text(&merge),
            repairs: Box::new([]),
            resolutions: Box::new([]),
        },
        selections: Box::new([closer::Selection {
            pull: row(&world, landing).pull.expect("landing pull"),
            line: None,
        }]),
        goal_finish: None,
    };
    assert_eq!(result_words(&world, closer), closer::words(&expected, 4096).as_ref());
    world.advance_ticks(300);
    world.close();
}

#[test]
fn a_far_diverged_goal_closes_lands_and_reports_without_comparisons() {
    use skein_forge::api::Read;
    let (mut world, goal, branch) = goal_world_with_ci(true, true, None, false, true, STEPS, Some(64));
    let mut goal_tips = Vec::new();
    for n in 0_u8..21 {
        let tip = world.run_push_edit(&goal, &branch, b"goal", &[n], 1);
        goal_tips.push(translate::commit(tip));
    }
    for n in 0_u8..22 {
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"main", &[n], 1)
            .expect("main advances independently");
    }
    let main = translate::commit(branch_tip(&mut world, b"main"));
    // The branch pushes above check their own diffs. Record the closer's reads separately.
    world.forge_reads = Some(Vec::new());
    let closer = make_closer(&mut world, &goal, 400);
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    finish_close(&mut world, close, &branch, &job);
    wait_ended(&mut world, close);
    let tip = translate::commit(branch_tip(&mut world, &branch));
    goal_tips.push(tip);
    let landing = wait_landing(&mut world, closer);
    let admitted = world.forge_reads.as_ref().expect("recorded reads").len();
    wait_ended(&mut world, closer);
    let change::State::Landed { merge, .. } = row(&world, landing).change.state else { panic!("landing merged") };
    assert_eq!(translate::commit(branch_tip(&mut world, b"main")), merge);
    assert!(!result_words(&world, closer).is_empty(), "closer reported");
    let reads = world.forge_reads.as_ref().expect("recorded reads");
    assert!(
        reads[..admitted].iter().any(|(_, read)| *read == Read::Commits { before: main, after: tip, page: 1 }),
        "containment reads the ancestry range for the diverged branch"
    );
    for (index, (_, read)) in reads.iter().enumerate() {
        let Read::Compare { before, after } = read else { continue };
        // Once the change is admitted, its landing guard reads the diff of the exact candidate.
        if index >= admitted && *before == main && *after == tip {
            continue;
        }
        assert!(
            !(([*before, *after].contains(&main) || [*before, *after].contains(&merge))
                && (goal_tips.contains(before) || goal_tips.contains(after))
                || (goal_tips.contains(before) && goal_tips.contains(after))),
            "containment reads no full comparison: {read:?}"
        );
    }
    world.close();
}

#[test]
fn a_closer_does_not_take_party_words() {
    const CLOSE_CALL: u64 = 93;
    let (mut world, goal, _) = goal_world(true, true);
    let closer = make_closer(&mut world, &goal, CLOSE_CALL);
    let _running = close_job(&mut world);
    super::party_words::not_offered(&mut world, closer);
}

// temper/docs/design/protocol/hooks.md, 4.2 and 5.
#[test]
fn a_closer_makes_a_find_close_job_without_a_hook_read() {
    use temper_protocol_worker_wire::v1::{self, Record};
    let (mut world, goal, branch) =
        goal_world_with_updates(CloseKind::Declared, true, None, false, true, STEPS, None, false, None, 1);
    let change = add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    world.forge_reads = Some(Vec::new());
    let closer = make_closer(&mut world, &goal, 94);
    let job = close_job(&mut world);
    assert_eq!(job.kind, jig_domain_link::JobKind(forge_top::CLOSE_KIND));
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    assert_eq!(closer_row(&world, closer).expect("closer row").close_changes.as_ref(), &[close]);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("close job spec");
    let request = format!(r#"{{"version":1,"goal":{},"changes":[{{"task":{},"landed":true}}]}}"#, goal.task, change);
    let parameters = &live_task(&world, close).spec.parameters;
    assert!(parameters.contains(&tasks::Parameter::Bytes { name: 17, value: request.clone().into_bytes().into() }));
    assert!(!parameters.iter().any(|p| matches!(
        p,
        tasks::Parameter::Bytes { name: 20, .. }
            | tasks::Parameter::Number { name: 20, .. }
            | tasks::Parameter::Resource { name: 20, .. }
    )));
    assert_eq!(spec.request.as_ref(), request.as_bytes());
    assert_eq!(spec.command.as_ref(), b"repo/.temper/hooks/close");
    assert!(spec.refusal);
    super::merge_job::assert_no_hook_reads(&world);
    world.close();
}

#[test]
fn a_closer_lands_after_its_close_job_finds_no_hook() {
    let (mut world, goal, branch) =
        goal_world_with_updates(CloseKind::Declared, true, None, false, true, STEPS, None, false, None, 1);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = make_closer(&mut world, &goal, 94);
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    super::close_change::finish_with(&mut world, &job, br#"{"settled":[],"hook":"none"}"#);
    let landing = wait_landing(&mut world, closer);
    assert!(matches!(&ended(&world, close).expect("close ended").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words , .. }))
        if words.as_ref() == b"Nothing to settle."
    ));
    assert_eq!(row(&world, landing).branch.as_ref(), branch.as_ref());
    assert_eq!(row(&world, landing).base.as_ref(), b"main");
    world.close();
}

#[test]
fn a_closer_skips_close_when_kind_four_is_undeclared() {
    let (mut world, goal, branch) = goal_world(false, true);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = make_closer(&mut world, &goal, 94);
    wait_ended(&mut world, closer);
    let row = closer_row(&world, closer).expect("closer row");
    assert!(row.close_changes.is_empty());
    assert_eq!(row.landing_changes.len(), 1);
    assert_eq!(world.jobs.len(), 0);
    world.advance_ticks(300);
    world.close();
}

pub(super) fn wait_held(world: &mut World, task: u64, goal: u64) {
    for _ in 0..STEPS {
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. })
            && matches!(live_task(world, task).escalation, tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), .. } if holder == goal)
        {
            return;
        }
        world.tick();
    }
    panic!(
        "T{task} did not escalate to goal T{goal}: {:?}; {:?}",
        live_task(world, task).phase,
        live_task(world, task).escalation
    )
}

pub(super) fn refuse_close(world: &mut World) -> u64 {
    let mut close = None;
    for _ in 0..=world.env.limits.tasks.retries.permanent.retries {
        let job = close_job(world);
        let tasks::Party::Task(task) = live_task(world, job.run.raw()).requester else { panic!("close change") };
        close = Some(task);
        let event = world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
                detail: b"close delivery refused".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
    }
    close.expect("close attempted")
}

#[test]
fn a_closers_failed_close_change_holds_it_and_its_release_retries() {
    let (mut world, goal, branch) = goal_world(true, true);
    world.pace_forge_resume_on_tick();
    let closer = make_closer(&mut world, &goal, 93);
    let close = refuse_close(&mut world);
    wait_held(&mut world, close, goal.task);
    assert!(matches!(
        row(&world, close).change.state,
        change::State::Held { hold: change::Hold { cause: change::Cause::Failed, .. }, .. }
    ));
    assert!(matches!(
        goal_control(
            &mut world,
            &goal,
            94,
            engine::Tool::Cancel { target: close, reason: b"retry the close step".as_slice().into() }
        ),
        engine::CallAnswer::Controlled
    ));
    wait_ended(&mut world, close);
    wait_held(&mut world, closer, goal.task);
    assert_eq!(
        closer_row(&world, closer).expect("held closer").closer.hold,
        Some(closer::Hold::ClosingStep { step: closer::Step::Close, change: close })
    );
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, closer).phase else {
        panic!("hold account")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("close account") };
    assert!(words.starts_with(format!("the close step's change T{close} ended cancelled").as_bytes()));
    let revision = live_task(&world, closer).revisions.hold;
    let answer = goal_control(&mut world, &goal, 95, engine::Tool::Release { target: closer, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    let goal = controlling_goal(&mut world, &goal);
    super::goal_closes::park_goal(&mut world, &goal);
    let job = close_job(&mut world);
    let tasks::Party::Task(second) = live_task(&world, job.run.raw()).requester else { panic!("second close") };
    assert_ne!(second, close);
    assert_eq!(closer_row(&world, closer).expect("retry row").close_changes.as_ref(), &[close, second]);
    finish_close(&mut world, second, &branch, &job);
    wait_ended(&mut world, closer);
    world.advance_ticks(300);
    world.close();
}

#[test]
fn a_goal_reads_the_resolution_under_its_closers_conflicting_landing() {
    use crate::host_calls::scripted_task_read;
    let (mut world, goal, branch) =
        goal_world_with_updates(CloseKind::Undeclared, true, None, false, true, STEPS, None, true, None, 1);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"First", b"conflicting", 1)
        .expect("main conflicts with goal");
    let closer = make_closer(&mut world, &goal, 94);
    let landing = wait_landing(&mut world, closer);
    let goal = controlling_goal(&mut world, &goal);
    let text = scripted_task_read(&mut world, &goal, 95, landing, false);
    assert!(text.contains(&format!("Task {landing}")), "{text}");
    assert!(!text.contains("refused"), "{text}");
    let resolver = producer_for(&mut world, landing);
    assert_eq!(live_task(&world, resolver.task).requester, tasks::Party::Task(landing));
    assert!(matches!(resolver.workspace.repositories[0].start,
        engine::ForgeStart::Merge { base: expected, .. } if expected == translate::commit(base)));
    let specification = String::from_utf8(live_task(&world, resolver.task).spec.words.to_vec()).expect("specification");
    let text = scripted_task_read(&mut world, &goal, 96, resolver.task, false);
    assert!(text.contains(&specification), "{text}");
    assert!(text.contains("active"), "{text}");
    let old = branch_tip(&mut world, &branch);
    let tree = world.files_with(base, &[(b"First", b"resolved")]);
    let merge = fake::merge_commit(&mut world.fake, &world.fake_env.limits, old, base, tree, b"Resolve closer landing")
        .expect("resolution commit");
    world.run_push(&resolver, &branch, merge, 1);
    finish_run(
        &mut world,
        &resolver,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Resolved closer landing".as_slice().into()),
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"Done: resolved the closer landing conflict.".as_slice().into(),
        },
    );
    wait_ended(&mut world, resolver.task);
    assert!(
        test_access::core(world.root.test_engine()).tasks.task(resolver.task).is_none(),
        "resolver retained outside the core"
    );
    let text = scripted_task_read(&mut world, &goal, 97, resolver.task, true);
    assert!(text.contains("Done: resolved the closer landing conflict."), "{text}");
    // The result is readable before its admitted landing follow-up has finished.
    // Finish that work before taking the frozen restart snapshot.
    wait_ended(&mut world, landing);
    world.close();
}

#[test]
fn a_closers_landing_held_escalates_to_the_goal() {
    let (mut world, goal, branch) = goal_world_in(false, true, None, true);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let mut head = branch_tip(&mut world, &branch);
    status(&mut world, head, raw::Check::Pending);
    let closer = make_closer(&mut world, &goal, 94);
    let landing = wait_landing(&mut world, closer);
    for number in 0..world.env.limits.forge.change_policy.repairs {
        let before = world.assigned.len();
        status(&mut world, head, raw::Check::Failed);
        let repair = reviews::next_assignment(&mut world, before);
        assert_eq!(live_task(&world, repair.task).requester, tasks::Party::Task(landing));
        head = world.run_push_edit(&repair, &branch, b"repair", &number.to_be_bytes(), 1);
        status(&mut world, head, raw::Check::Pending);
        finish_run(
            &mut world,
            &repair,
            tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Repair".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"repair pushed".as_slice().into(),
            },
        );
        for _ in 0..STEPS {
            if row(&world, landing).change.state == (change::State::Checking { head: translate::commit(head) }) {
                break;
            }
            world.tick();
        }
    }
    status(&mut world, head, raw::Check::Failed);
    wait_held(&mut world, landing, goal.task);
    assert!(matches!(
        row(&world, landing).change.state,
        change::State::Held { hold: change::Hold { cause: change::Cause::Repairs, .. }, .. }
    ));
    assert!(matches!(live_task(&world, closer).phase, tasks::Phase::Active(_)));
    let name = forge_top::Name {
        forge: forge_world::REPO.forge,
        repository: forge_world::REPO.repository,
        what: forge_top::What::Pull(row(&world, landing).pull.expect("landing pull")),
    };
    let pull = Key::Forge(forge_top::Key::PullState(name));
    let mut watched = false;
    for _ in 0..STEPS {
        if let Some(Record::Forge { row }) = world.store.rows.get(&pull)
            && let forge_top::Stored::PullState(pull) = row.as_ref()
        {
            watched = pull.head == translate::commit(head) && pull.ci == skein_forge::api::Ci::Failed;
        }
        if watched {
            break;
        }
        world.tick();
    }
    assert!(watched, "the pull watch catches the gathered head before the restart oracle");
    world.close();
}

pub(super) fn updating_landing(close: bool) -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    updating_landing_with_stall(close, None)
}

pub(super) fn updating_landing_with_stall(
    close: bool,
    stall: Option<Duration>,
) -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    let (mut world, goal, branch) =
        goal_world_with_updates(CloseKind::fixture(close), true, None, true, true, STEPS, None, true, stall, 1);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let main = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"base", b"new main", 1)
        .expect("main advances");
    status(&mut world, main, raw::Check::Passed);
    let closer = make_closer(&mut world, &goal, 94);
    if close {
        let job = close_job(&mut world);
        let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
        finish_close(&mut world, close, &branch, &job);
        wait_ended(&mut world, close);
        assert!(matches!(row(&world, close).change.state, change::State::Landed { .. }));
    }
    let landing = wait_landing(&mut world, closer);
    for _ in 0..STEPS {
        world.tick();
        if matches!(row(&world, landing).change.state, change::State::Updating { .. }) {
            break;
        }
    }
    assert!(
        matches!(row(&world, landing).change.state, change::State::Updating { .. }),
        "{:?}",
        row(&world, landing).change.state
    );
    assert_eq!(world.writes.iter().filter(|write| matches!(write, skein_forge::api::Write::Update { .. })).count(), 0);
    (world, goal, branch, closer, landing)
}

fn pending_landing() -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    // Hold/release stories judge each ended landing, rather than automatic attempts.
    pending_landing_with_attempts(1)
}

fn pending_landing_with_attempts(attempts: u8) -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    let (mut world, goal, branch) =
        goal_world_with_updates(CloseKind::Undeclared, true, None, true, true, STEPS, None, false, None, attempts);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let head = branch_tip(&mut world, &branch);
    status(&mut world, head, raw::Check::Pending);
    let closer = make_closer(&mut world, &goal, 94);
    let landing = wait_landing(&mut world, closer);
    (world, goal, branch, closer, landing)
}

fn cancel_landing(world: &mut World, goal: &engine::Assignment, landing: u64) {
    let answer = goal_control(
        world,
        goal,
        95,
        engine::Tool::Cancel { target: landing, reason: b"end this landing".as_slice().into() },
    );
    assert!(matches!(answer, engine::CallAnswer::Controlled), "{answer:?}");
    wait_ended(world, landing);
}

pub(super) fn assert_hold_words(world: &World, task: u64, expected: &str) {
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(world, task).phase else { panic!("held account") };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold words") };
    assert_eq!(core::str::from_utf8(words).expect("hold UTF-8"), expected);
}

pub(super) fn next_landing(world: &mut World, closer: u64, count: usize) -> u64 {
    for _ in 0..STEPS {
        if closer_row(world, closer).expect("closer").landing_changes.len() == count {
            break;
        }
        world.tick();
    }
    assert_eq!(
        closer_row(world, closer).expect("closer").landing_changes.len(),
        count,
        "an ended attempt below the bound must retry without holding"
    );
    closer_row(world, closer).expect("closer").closer.landing.expect("next landing")
}

#[test]
fn cancelled_landings_retry_to_the_project_bound_and_release_adds_one_attempt() {
    let (mut world, goal, _, closer, first) = pending_landing_with_attempts(3);
    let spend = live_task(&world, first).numbers.budget;
    let runs = world.assigned.iter().filter(|run| run.task == goal.task).count();
    let mut landing = first;
    for count in 1..=3 {
        // The owner cancels the attempt without waking the goal and borrowing the closer's funds.
        super::cancel_task_with_key(&mut world, landing, u8::try_from(120 + count).expect("cancel key"));
        assert_eq!(row(&world, landing).change.ended_held, None);
        if count < 3 {
            landing = next_landing(&mut world, closer, count + 1);
            assert_eq!(
                live_task(&world, landing).numbers.budget,
                spend,
                "an unspent cancelled attempt returns its half"
            );
            assert_eq!(live_task(&world, closer).revisions.hold, 0);
            assert_eq!(world.assigned.iter().filter(|run| run.task == goal.task).count(), runs);
        }
    }
    wait_held(&mut world, closer, goal.task);
    assert_hold_words(
        &world,
        closer,
        &format!("the landing T{landing} ended cancelled; attempts ended without landing: 3, the project's bound 3"),
    );
    let revision = live_task(&world, closer).revisions.hold;
    let answer = goal_control(&mut world, &goal, 96, engine::Tool::Release { target: closer, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    let run = current_goal(&world, goal.task).expect("goal that released the closer");
    super::goal_closes::park_goal(&mut world, &run);
    landing = next_landing(&mut world, closer, 4);
    super::cancel_task_with_key(&mut world, landing, 124);
    wait_held(&mut world, closer, goal.task);
    assert_hold_words(
        &world,
        closer,
        &format!("the landing T{landing} ended cancelled; attempts ended without landing: 4, the project's bound 3"),
    );
    world.close();
}

#[test]
fn cancelled_close_changes_count_their_attempts_alone() {
    let (mut world, goal, _) =
        goal_world_with_updates(CloseKind::Declared, true, None, true, true, STEPS, None, false, None, 3);
    let closer = make_closer(&mut world, &goal, 93);
    let mut close = 0;
    for _ in 0..3 {
        let job = close_job(&mut world);
        let tasks::Party::Task(task) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
        close = task;
        let answer = goal_control(
            &mut world,
            &goal,
            95,
            engine::Tool::Cancel { target: close, reason: b"Retry close".as_slice().into() },
        );
        assert!(matches!(answer, engine::CallAnswer::Controlled), "{answer:?}");
        let event = world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Finished {
                result: br#"{"settled":[]}"#.as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
        wait_ended(&mut world, close);
    }
    wait_held(&mut world, closer, goal.task);
    assert_hold_words(
        &world,
        closer,
        &format!(
            "the close step's change T{close} ended cancelled; attempts ended without landing: 3, the project's bound 3"
        ),
    );
    assert_eq!(closer_row(&world, closer).expect("closer").close_changes.len(), 3);
    assert!(closer_row(&world, closer).expect("closer").landing_changes.is_empty());
    world.close();
}

fn base_holds_goal(world: &mut World, branch: &[u8]) {
    let head = branch_tip(world, branch);
    let old = branch_tip(world, b"main");
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit: head, expected: Some(old) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
}

fn release_ended_landing(base_holds: bool, restart: bool) {
    let (mut world, goal, branch, closer, landing) = pending_landing();
    cancel_landing(&mut world, &goal, landing);
    wait_held(&mut world, closer, goal.task);
    assert_eq!(
        closer_row(&world, closer).expect("held closer").closer.hold,
        Some(closer::Hold::ClosingStep { step: closer::Step::Land, change: landing })
    );
    if restart {
        let mut cut = false;
        for _ in 0..STEPS {
            if temper_engine_domain_world::tier_runs::restart_cut(&world) {
                cut = true;
                break;
            }
            world.tick();
        }
        assert!(cut, "restart between hold and release");
        world.restart_same();
        world.until(Until::Ready);
        wait_held(&mut world, closer, goal.task);
    }
    if base_holds {
        base_holds_goal(&mut world, &branch);
    }
    world.fake_env.limits.latency_min = Duration::from_secs(1);
    world.fake_env.limits.latency_max = Duration::from_secs(1);
    let revision = live_task(&world, closer).revisions.hold;
    let answer = goal_control(&mut world, &goal, 96, engine::Tool::Release { target: closer, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    for _ in 0..STEPS {
        if closer_row(&world, closer).expect("released closer").closer.retry == Some(closer::Step::Land) {
            break;
        }
        world.tick();
    }
    let progress = &closer_row(&world, closer).expect("released closer").closer;
    assert_eq!(progress.retry, Some(closer::Step::Land), "release survives the containment read");
    assert_eq!(progress.hold, None);
    world.fake_env.limits.latency_min = Duration::ZERO;
    world.fake_env.limits.latency_max = Duration::ZERO;
    if base_holds {
        wait_ended(&mut world, closer);
        let output = core::str::from_utf8(result_words(&world, closer)).expect("report UTF-8");
        assert!(output.contains("The landing: none, its base already held the goal's branch."), "{output}");
        assert_eq!(closer_row(&world, closer).expect("reported closer").landing_changes.as_ref(), &[landing]);
    } else {
        for _ in 0..STEPS {
            if closer_row(&world, closer).expect("retry closer").landing_changes.len() == 2 {
                break;
            }
            world.tick();
        }
        let row = closer_row(&world, closer).expect("retry closer");
        assert_eq!(row.landing_changes.len(), 2, "release makes a new landing, not another hold: {row:?}");
        assert_ne!(row.closer.landing, Some(landing));
        assert_eq!(row.closer.hold, None);
    }
    world.close();
}

#[test]
fn a_cancelled_landing_release_makes_a_new_landing() {
    release_ended_landing(false, false);
}

#[test]
fn a_cancelled_landing_release_makes_its_new_landing_at_the_moved_head() {
    let (mut world, goal, branch, closer, landing) = pending_landing();
    let old = branch_tip(&mut world, &branch);
    for _ in 0..STEPS {
        if row(&world, landing).change.last_head == Some(translate::commit(old)) {
            break;
        }
        world.tick();
    }
    assert_eq!(row(&world, landing).change.last_head, Some(translate::commit(old)));
    cancel_landing(&mut world, &goal, landing);
    wait_held(&mut world, closer, goal.task);
    let controlling_goal_for_work = controlling_goal(&mut world, &goal);
    let moved = super::goal_landing::land_into_goal(&mut world, &controlling_goal_for_work, &branch, 97, b"later");
    assert_ne!(moved, old);
    status(&mut world, moved, raw::Check::Pending);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch.clone()),
            key: None,
        },
    })));
    let revision = live_task(&world, closer).revisions.hold;
    let answer = goal_control(&mut world, &goal, 96, engine::Tool::Release { target: closer, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    for _ in 0..STEPS {
        world.tick();
        if let Some(new) = closer_row(&world, closer).and_then(|row| row.closer.landing)
            && new != landing
            && world.store.rows.contains_key(&Key::Forge(forge_top::Key::ChangeHot(new)))
            && row(&world, new).change.last_head.is_some()
        {
            break;
        }
    }
    let new = closer_row(&world, closer).expect("released closer").closer.landing.expect("new landing");
    assert_ne!(new, landing);
    assert_eq!(
        row(&world, new).change.last_head,
        Some(translate::commit(moved)),
        "release reads the moved goal tip, not the ended landing's head"
    );
    world.close();
}

#[test]
fn a_cancelled_landing_release_reports_if_main_now_holds_the_goal() {
    release_ended_landing(true, false);
}

#[test]
fn an_ended_landing_release_survives_restart() {
    for base_holds in [false, true] {
        release_ended_landing(base_holds, true);
    }
}

#[test]
fn a_failed_landing_reports_without_holding_if_main_holds_the_goal() {
    let (mut world, goal, branch, closer, landing) = pending_landing();
    base_holds_goal(&mut world, &branch);
    world.fake_env.limits.latency_min = Duration::from_secs(1);
    world.fake_env.limits.latency_max = Duration::from_secs(1);
    let answer = goal_control(
        &mut world,
        &goal,
        95,
        engine::Tool::Cancel { target: landing, reason: b"stop the failed landing".as_slice().into() },
    );
    assert!(matches!(answer, engine::CallAnswer::Controlled), "{answer:?}");
    wait_ended(&mut world, landing);
    assert!(!closer_row(&world, closer).expect("closer still deciding").done);
    // Supply the failed terminal account while the closer reads containment.
    world.send(engine::Event::Forge(Box::new(forge_top::Event::ChangeEnding {
        task: landing,
        ending: forge_top::Ending::Failed { line: b"landing failed".as_slice().into() },
    })));
    for _ in 0..STEPS {
        if matches!(row(&world, landing).ending, Some(forge_top::Ending::Failed { .. })) {
            break;
        }
        world.tick();
    }
    assert!(matches!(row(&world, landing).ending, Some(forge_top::Ending::Failed { .. })));
    world.fake_env.limits.latency_min = Duration::ZERO;
    world.fake_env.limits.latency_max = Duration::ZERO;
    wait_ended(&mut world, closer);
    let output = core::str::from_utf8(result_words(&world, closer)).expect("report UTF-8");
    assert!(output.contains("The landing: none, its base already held the goal's branch."), "{output}");
    assert_eq!(ended(&world, closer).expect("closer ended").revisions.hold, 0, "the closer never held");
    world.close();
}

#[test]
fn a_closer_survives_restart() {
    use temper_engine_domain_world::ends::{Bound, Expect};
    let (mut world, goal, branch) = goal_world(true, true);
    let closer = make_closer(&mut world, &goal, 93);
    world.ends.faults_stop(world.env.now);
    world.ends.expect(closer, Expect::Ends, Bound { minutes: 10, steps: 4000 }).expect("nonzero bound");
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    finish_close(&mut world, close, &branch, &job);
    let mut cut = false;
    for _ in 0..STEPS {
        if matches!(row(&world, close).change.state, change::State::Landed { .. })
            && closer_row(&world, closer).expect("closer").closer.landing.is_none()
            && temper_engine_domain_world::tier_runs::restart_cut(&world)
        {
            cut = true;
            break;
        }
        world.tick();
    }
    assert!(cut, "cut between close landing and goal landing");
    let saved = closer_row(&world, closer).expect("closer durable").clone();
    world.restart_same();
    wait_ended(&mut world, closer);
    let restored = closer_row(&world, closer).expect("closer restored");
    assert_eq!(restored.close_changes, saved.close_changes);
    assert_eq!(restored.landing_changes.len(), 1);
    assert!(result_words(&world, closer).starts_with(b"Goal T"));
    world.advance_ticks(300);
    world.close();
}

pub(super) fn new_work(world: &mut World, goal: &engine::Assignment, call: u64) -> (u64, engine::Assignment) {
    let change = engine::ChangeCall::words(b"New work".as_slice().into(), None);
    let answer = goal_control(world, goal, call, engine::Tool::Change { changes: Box::new([change]) });
    let engine::CallAnswer::Delegated(made) = answer else {
        panic!("new work: {answer:?}; errors {:?}", world.call_errors)
    };
    let work = made[0].task;
    (work, producer_for(world, work))
}

fn closer_waits_for(world: &mut World, goal: &engine::Assignment, closer: u64, work: u64, call: u64) {
    let mut amendment = temper_engine_domain_world::fixtures::task_amendment(None, None, b"Wait for new work");
    amendment.dependencies = Some(Box::new([work]));
    let revision = live_task(world, closer).revisions.spec;
    let answer = goal_control(
        world,
        goal,
        call,
        engine::Tool::Amend { target: closer, revision, amendment, keep_parameters: false },
    );
    assert!(matches!(answer, engine::CallAnswer::Amended { .. }), "{answer:?}");
}

#[test]
fn a_closer_waits_for_work_and_closes_again() {
    let (mut world, goal, branch) = goal_world_in(true, true, None, true);
    let closer = make_closer(&mut world, &goal, 93);
    let job = close_job(&mut world);
    let tasks::Party::Task(first) = live_task(&world, job.run.raw()).requester else { panic!("first close") };
    finish_close(&mut world, first, &branch, &job);
    let landing = wait_landing(&mut world, closer);
    let (work, producer) = new_work(&mut world, &goal, 94);
    closer_waits_for(&mut world, &goal, closer, work, 95);
    assert_eq!(live_task(&world, closer).waiting_on.as_ref(), &[work]);
    assert_eq!(closer_row(&world, closer).expect("kept closer").close_changes.as_ref(), &[first]);
    produce(&mut world, work, &branch, &producer, b"New work", b"done");
    let tip = branch_tip(&mut world, &branch);
    let goal = controlling_goal(&mut world, &goal);
    super::goal_closes::park_goal(&mut world, &goal);
    let job = close_job(&mut world);
    let tasks::Party::Task(second) = live_task(&world, job.run.raw()).requester else { panic!("second close") };
    assert_ne!(second, first);
    // The branch observation and the next close job are independent.
    for _ in 0..STEPS {
        if row(&world, landing).change.last_head == Some(translate::commit(tip)) {
            break;
        }
        world.tick();
    }
    assert_eq!(row(&world, landing).change.last_head, Some(translate::commit(tip)));
    assert_eq!(closer_row(&world, closer).expect("reclosed").close_changes.as_ref(), &[first, second]);
    finish_close(&mut world, second, &branch, &job);
    wait_ended(&mut world, second);
    let head = branch_tip(&mut world, &branch);
    status(&mut world, head, raw::Check::Passed);
    wait_ended(&mut world, closer);
    let output = core::str::from_utf8(result_words(&world, closer)).expect("report UTF-8");
    assert!(output.contains(&format!("- T{first} Settle goal")), "{output}");
    assert!(output.contains(&format!("- T{second} Settle goal")), "{output}");
    world.advance_ticks(300);
    world.close();
}

#[test]
fn a_red_after_the_closers_landing_is_news_for_the_goal() {
    use temper_engine_domain_world::tier_runs;
    let (mut world, goal, branch) = goal_world_in(false, true, Some(tier_runs::Tier::default()), false);
    add_change(&mut world, &goal, &branch, 93, b"failures", b"done");
    let tip = branch_tip(&mut world, &branch);
    status(&mut world, tip, raw::Check::Passed);
    let closer = make_closer(&mut world, &goal, 94);
    let landing = wait_landing(&mut world, closer);
    for _ in 0..4000 {
        if !tier_runs::red_news(&world, goal.task).is_empty()
            && tier_runs::tier(&world).record.run.is_none()
            && matches!(row(&world, landing).change.state, change::State::Red { .. })
        {
            break;
        }
        tier_runs::tick(&mut world);
    }
    let news = tier_runs::red_news(&world, goal.task);
    assert!(
        !news.is_empty(),
        "red reaches goal; landing {:?}; tiers {:?}",
        row(&world, landing).change.state,
        world
            .store
            .rows
            .values()
            .filter_map(|r| match r {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::Tier(tier) => Some(&tier.record),
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .collect::<Vec<_>>()
    );
    assert!(
        matches!(row(&world, landing).change.state, change::State::Red { .. }),
        "landing {:?}; news {:?}",
        row(&world, landing).change.state,
        news.iter().map(|word| String::from_utf8_lossy(&word.words)).collect::<Vec<_>>()
    );
    assert!(!live_task(&world, closer).inbox.iter().any(|word| word.words.starts_with(b"Red after landing:")));
    let landings = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Subscription(sub) if sub.task == goal.task => match &sub.topic {
                    forge_top::Topic::Landings { branch, .. } => Some(branch.as_ref()),
                    _ => None,
                },
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect::<Vec<_>>();
    assert!(!landings.contains(&b"main".as_slice()), "no main landings while the closer verifies: {landings:?}");
    assert!(landings.contains(&branch.as_ref()), "the goal keeps its branch's topic");
    tier_runs::posted(&mut world);
    world.close();
}

fn selection_change(world: &mut World, goal: &engine::Assignment, branch: &[u8], call: u64, title: &[u8]) {
    let assigned = world.assigned.len();
    let answer = world.scripted_call(
        goal,
        call,
        engine::Tool::Start { batch: Box::new([recipe_start(b"change", b"Implement or repair the goal")]) },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("goal change admitted: {answer:?}") };
    let producer = reviews::next_assignment(world, assigned);
    produce_with_status(world, made[0].task, branch, &producer, title, b"done", None);
}
fn selection_method(world: World) -> World {
    let method = core::str::from_utf8(goal_branch::SCRIPTED_GOAL)
        .expect("goal way")
        .replace("delegates = { change = {} }", "delegates = { change = {}, main = {} }");
    let method = format!(
        "{method}\n[tasks.main]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\ngates = []\nlanding = {{ ci = false, up_to_date = false }}\n"
    );
    goal_branch::method_with_files(world, &[(b".temper/ways/goal.toml", method.as_bytes())])
}

fn selection_world() -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    let mut world = prepared_world_with_method(
        CloseKind::Undeclared,
        None,
        false,
        false,
        0,
        None,
        false,
        None,
        1,
        selection_method,
    );
    let (goal, branch) = start_goal_in(&mut world, 92, true, GOAL_WORDS);
    fake::set_opening(&mut world.fake, b"org/repo", b"build", b"selection: full\n...");
    selection_change(&mut world, &goal, &branch, 93, b"source");
    let closer = make_closer(&mut world, &goal, 94);
    let landing = wait_landing(&mut world, closer);
    (world, goal, branch, closer, landing)
}

fn hold_selection_answer(world: &mut World, failed: bool) -> engine::Event {
    for _ in 0..STEPS {
        if let Some(index) = world.events.iter().position(|event| matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(), forge_top::Event::Client(skein_forge_client::Event::Answered { result, .. }) if match result { Ok(skein_forge::api::Answer::Job { .. }) => !failed, Err(skein_forge::api::Error::Refused) => failed, _ => false }))) {
            return world.events.remove(index).expect("independent forge job answer");
        }
        world.tick();
    }
    panic!("selection job answer not read")
}

#[test]
fn a_goals_report_quotes_each_main_pulls_ci_selection() {
    let (mut world, goal, _, closer, landing) = selection_world();
    let answer = hold_selection_answer(&mut world, false);
    assert!(ended(&world, landing).is_some(), "repair follows the landing");
    assert!(ended(&world, closer).is_none(), "report waits for selection reads");
    fake::set_opening(&mut world.fake, b"org/repo", b"build", b"cargo ...\n");
    let goal = controlling_goal(&mut world, &goal);
    let assigned = world.assigned.len();
    let delegated = world.scripted_call(
        &goal,
        95,
        engine::Tool::Start { batch: Box::new([recipe_start(b"main", b"Repair main")]) },
    );
    let engine::CallAnswer::Delegated(made) = delegated else { panic!("main repair admitted: {delegated:?}") };
    let repair = made[0].task;
    let producer = reviews::next_assignment(&mut world, assigned);
    let mut amendment = temper_engine_domain_world::fixtures::task_amendment(None, None, b"Wait for the main repair");
    amendment.dependencies = Some(Box::new([repair]));
    let revision = live_task(&world, closer).revisions.spec;
    let amended = world.scripted_call(
        &goal,
        97,
        engine::Tool::Amend { target: closer, revision, amendment, keep_parameters: false },
    );
    assert!(matches!(amended, engine::CallAnswer::Amended { .. }), "{amended:?}");
    world.events.push_front(answer);
    produce_with_status(&mut world, repair, b"main", &producer, b"Repair main", b"repaired", Some(raw::Check::Passed));
    assert_eq!(row(&world, repair).base.as_ref(), b"main");
    assert!(row(&world, repair).change.last_head.is_some());
    wait_ended(&mut world, closer);
    let landing_pull = row(&world, landing).pull.expect("landing pull");
    let repair_pull = row(&world, repair).pull.expect("repair pull");
    let output = core::str::from_utf8(result_words(&world, closer)).expect("report UTF-8");
    assert!(
        output.ends_with(&format!(
            "CI selection:\n- pull request #{landing_pull}: selection: full\n- pull request #{repair_pull}: unknown\n"
        )),
        "{output}"
    );
    world.advance_ticks(300);
    world.close();
}

#[test]
fn a_failed_log_read_reads_unknown() {
    let (mut world, goal, _, closer, landing) = selection_world();
    world.fail_job_reads = true;
    let answer = hold_selection_answer(&mut world, true);
    assert!(ended(&world, closer).is_none(), "report waits for the failed job read");
    world.events.push_front(answer);
    wait_ended(&mut world, closer);
    let pull = row(&world, landing).pull.expect("landing pull");
    let output = core::str::from_utf8(result_words(&world, closer)).expect("report UTF-8");
    assert!(output.ends_with(&format!("CI selection:\n- pull request #{pull}: unknown\n")), "{output}");
    let words = result_words(&world, closer).into();
    finish_run(&mut world, &goal, tasks::TaskResult::Report { raised: Box::new([]), words });
    wait_ended(&mut world, goal.task);
    world.advance_ticks(300);
    world.close();
}

fn reading_containment() -> (World, engine::Assignment, u64) {
    let (mut world, goal, branch) = goal_world(false, true);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    world.hold_ancestry_answers = true;
    let task = make_closer(&mut world, &goal, 94);
    for _ in 0..80 {
        world.tick();
        if !world.held_ancestry_answers.is_empty() {
            return (world, goal, task);
        }
    }
    panic!("the closer is reading fresh containment");
}

#[test]
fn a_closers_containment_wait_in_its_document_becomes_a_hold() {
    use jig_domain_core::{AtBound, Bound, WaitKind, WaitObject, documents, reads};
    use temper_client_protocol_wire::waits::CLOSER_LANDING;
    let (mut world, goal, task) = reading_containment();
    super::tiers::sign_in(&mut world);
    let engine::Event::Forge(mut answer) = world.held_ancestry_answers.pop().expect("held containment answer") else {
        panic!("forge answer")
    };
    let forge_top::Event::Client(skein_forge_client::Event::Answered { result, .. }) = answer.as_mut() else {
        panic!("containment result")
    };
    *result = Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: true });
    world.events.push_front(engine::Event::Forge(answer));
    for _ in 0..STEPS {
        if live_task(&world, task).phase == tasks::Phase::Active(tasks::Active::Idle) {
            break;
        }
        world.tick();
    }
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task }) else {
        panic!("live task document for the closer")
    };
    let documents::Document::Task(document) = *document else { panic!("task document") };
    let [wait] = document.waits.as_slice() else { panic!("one containment wait: {:?}", document.waits) };
    assert_eq!(wait.kind, WaitKind::Step);
    let WaitObject::Procedure { step, .. } = wait.object else { panic!("procedure wait") };
    assert_eq!(step, CLOSER_LANDING);
    let Bound::At { at, then: AtBound::Hold } = wait.bound else { panic!("closer step's hold bound") };
    let remaining = Duration::from_nanos(at.as_nanos().saturating_sub(world.env.wall.as_nanos()));
    world.env.now = world.env.now.saturating_add(remaining);
    wait_held(&mut world, task, goal.task);
    let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } = &live_task(&world, task).phase
    else {
        panic!("a closing procedure hold")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("a hold account") };
    assert!(words.starts_with(b"no progress at landing for 30 minutes: waiting for whether main at "));
    assert!(words.ends_with(b"; the last answer: not there yet"));
    world.hold_ancestry_answers = false;
    world.events.extend(world.held_ancestry_answers.drain(..));
    world.close();
}

#[test]
fn a_closers_inflight_check_steps_nothing_until_the_next_start() {
    let (mut world, goal, task) = reading_containment();
    let saved = closer_row(&world, task).expect("closer before check").clone();
    let step = live_task(&world, task).attempt;
    let completion = live_task(&world, goal.task).turn() + 1;
    world.hold_write_answers = Some(HoldWrite::All);
    let event = world.protocol.call(
        CHANNEL,
        goal.task,
        goal.attempt,
        996,
        engine::Call {
            completion,
            position: 1,
            tool: engine::Tool::EffectForge {
                repository: forge_world::REPO,
                resource: forge_top::What::Repository,
                write: Box::new(skein_forge::api::Write::CreateIssue {
                    key: Box::new([]),
                    title: b"Hold settlement".as_slice().into(),
                    body: b"An in-flight write".as_slice().into(),
                }),
            },
        },
    );
    world.send(event);
    for _ in 0..80 {
        world.tick();
        if !world.held_write_answers.is_empty() {
            break;
        }
    }
    assert_eq!(world.held_write_answers.len(), 1, "a sent write holds the root in settling");
    world.send(engine::Event::Stop);
    world.hold_ancestry_answers = false;
    world.events.extend(world.held_ancestry_answers.drain(..));
    world.advance_ticks(80);
    assert!(world.drained.is_none());
    assert!(world.events.is_empty(), "the final check's answer has routed while the write stays held");
    assert_eq!(closer_row(&world, task), Some(&saved), "CloserChecked steps nothing while settling");
    assert_eq!(live_task(&world, task).attempt, step);
    assert_eq!(live_task(&world, task).phase, tasks::Phase::Active(tasks::Active::Due));
    world.release_write_answers();
    drain_stop(&mut world);
    world.restart_same();
    wait_ended(&mut world, task);
    assert!(closer_row(&world, task).expect("closer stepped on restart").done);
    world.close();
}

pub(crate) fn the_operator_hold_stops_the_goal_closers_land_step() {
    let (mut world, goal, branch) = goal_world(false, true);
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    world.drain_cut();
    let merged = world.merges;
    world.restart_with_landing_held(true);
    world.until(Until::Ready);
    let closer = make_closer(&mut world, &goal, 94);
    for _ in 0..300 {
        world.tick();
    }
    let row = closer_row(&world, closer).expect("waiting closer");
    assert!(row.landing_changes.is_empty(), "no land-step change is made under the operator hold");
    assert_eq!(world.merges, merged);
    world.drain_cut();
    world.restart_with_landing_held(false);
    wait_ended(&mut world, closer);
    assert_eq!(closer_row(&world, closer).expect("closer").landing_changes.len(), 1);
    world.close();
}
