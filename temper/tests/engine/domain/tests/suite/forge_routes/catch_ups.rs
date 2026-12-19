//! Catch-ups by way.
use super::catch_up::{check_job, finish_job};
use super::goal_branch::{branch_tip, forge_hold};
use super::goal_closer::wait_ended;
use super::goal_closes::hello_goal_worker;
use super::light_rules::change_row;
use super::merge_job::Writer;
use super::reviews::producer_for;
use super::ways;
use super::work;
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_forge_change as change;

const CHANNEL: Token = Token::new(7);
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const STEPS: u32 = 1000;
const GOAL_SPEND: u64 = 200_000;
const AFTER_EACH_LANDING: &str = "catch_up = 'after-each-landing'";
const MAIN_CHANGE: &[u8] = br#"
headline = "Land into main"
start = "change"
[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = "careful" }
contract = "change"
"#;

/// A deployment whose goal way holds its branch and asks for a catch-up after each landing in main.
fn world() -> World {
    let way = format!(
        r#"
headline = "Hold the work branch"
start = "goal"
[tasks.goal]
executor = {{ agent = "careful" }}
contract = "report"
tracked = true
holds = ["branch"]
into = "base"
{AFTER_EACH_LANDING}
gates = []
landing = {{ ci = false, up_to_date = false }}
delegates = {{ change = {{}} }}
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = {{ ci = false, up_to_date = false }}
[tasks.build]
executor = {{ agent = "careful" }}
contract = "change"
"#
    );
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let defaults = goal_branch::stock_defaults();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            goal_closer: true,
            merge_kind: true,
            settings_owner: Some(forge_top::user_key(1, 7)),
            landing_deployment: Some(Box::new([engine::LandingRule {
                sets: Box::new([]),
                connector: 1,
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
            }])),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = work::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['held', 'main-change']\n"),
            (b".temper/ways/held.toml", way.as_bytes()),
            (b".temper/ways/main-change.toml", MAIN_CHANGE),
            (work::CHARTER, work::CHARTER_WORDS),
        ],
    );
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    hello_goal_worker(&mut world, CHANNEL, 0, spend, Box::new([protocol::merge_bound()]));
    world
}

fn start(world: &mut World, key: u8, way: &[u8], budget: u64) -> u64 {
    let mut call = work::call(Some(way));
    call.values.budget = Some(tasks::TemplateBudget::Amount(budget));
    work::started(work::start(world, key, call), way).0
}

fn branch(goal: u64, root: u64) -> Box<[u8]> {
    format!("temper/{root}/g{goal}").into_bytes().into_boxed_slice()
}

fn goal(world: &mut World, budget: u64) -> (engine::Assignment, Box<[u8]>, u64) {
    let at = world.assigned.len();
    let task = start(world, 150, b"held", budget);
    let run = reviews::next_assignment(world, at);
    assert_eq!(run.task, task);
    let branch = branch(task, task);
    let head = branch_tip(world, &branch);
    world.until(Until::Ready);
    (run, branch, head)
}

fn main_landing(world: &mut World, key: u8, file: &[u8]) -> u64 {
    let task = start(world, key, b"main-change", 25_000);
    deliver(world, task, file);
    branch_tip(world, MAIN)
}

fn deliver(world: &mut World, task: u64, file: &[u8]) {
    let producer = producer_for(world, task);
    ways::produce(world, task, &producer, &[(file, b"New work")], None);
    ways::landed(world, task);
    wait_ended(world, task);
}

fn catch_ups(world: &World, goal: u64) -> Vec<u64> {
    let mut tasks: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|r| match r {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
                if row.requester == tasks::Party::Task(goal)
                    && (row.spec.words.starts_with(b"Catch goal ")
                        || row.spec.words.starts_with(b"Catch milestone ")) =>
            {
                Some(row.number)
            }
            _ => None,
        })
        .collect();
    tasks.sort_unstable();
    tasks
}

pub(super) fn await_catch_up(world: &mut World, goal: u64, index: usize, base_name: &[u8], tip: u64) -> u64 {
    for _ in 0..STEPS {
        if let Some(task) = catch_ups(world, goal).get(index) {
            let row = live_task(world, *task);
            let hex = forge_top::commit_text(&translate::commit(tip));
            let base_name = std::str::from_utf8(base_name).expect("branch name");
            let hex = std::str::from_utf8(&hex[..12]).expect("twelve hex digits");
            let kind = if tasks::gathering::executor(live_task(world, goal).executor()) { "milestone" } else { "goal" };
            assert_eq!(
                row.spec.words.as_ref(),
                format!("Catch {kind} {goal} up from {base_name} at {hex}.").as_bytes()
            );
            assert_eq!(row.recipe, None, "a catch-up is not a way edge");
            return *task;
        }
        world.tick();
    }
    panic!(
        "no catch-up T{goal} at {tip}; diagnostics: {:?}",
        std::iter::from_fn(|| world.root.pop_fact()).collect::<Vec<_>>()
    );
}

fn next_job(world: &mut World, task: u64) -> host::JobAssignment {
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            return world.jobs.remove(0);
        }
        world.tick();
    }
    let row = change_row(world, task);
    panic!(
        "no merge job for T{task}: {:?}; delegate {:?}",
        row.change.state,
        row.delegate.and_then(|(child, _)| test_access::core(world.root.test_engine()).tasks.task(child))
    );
}

fn land_catch_up(world: &mut World, task: u64, branch: &[u8], head: u64, base: u64) {
    let job = next_job(world, task);
    check_job(world, task, &job, branch, head, base);
    assert_eq!(change_row(world, task).questions.route, change::Route::Up);
    let contents = format!("Merged base {base}\n").into_bytes().into_boxed_slice();
    let merged = fake::merge_commit(
        &mut world.fake,
        &world.fake_env.limits,
        head,
        base,
        Box::new([raw::File { path: b"merged".as_slice().into(), content: contents.clone() }]),
        b"Catch up",
    )
    .expect("fake job made a merge with both parents");
    Writer::Job(CHANNEL, &job).push(world, merged);
    finish_job(world, &job, b"{\"left\":[]}");
    for _ in 0..STEPS {
        if matches!(change_row(world, task).change.state, change::State::Landed { .. }) {
            break;
        }
        world.tick();
    }
    let row = change_row(world, task);
    assert!(
        matches!(row.change.state, change::State::Landed { .. }),
        "T{task} did not land: {:?}; ending: {:?}; pull {:?}",
        row.change.state,
        row.ending,
        row.pull
    );
    wait_ended(world, task);
    let tip = branch_tip(world, branch);
    let number = change_row(world, task).pull.expect("catch-up pull");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("the landed catch-up's pull")
    };
    assert_eq!(pull.base.as_ref(), branch);
    assert_eq!(pull.merged, Some(tip));
    assert_eq!(
        world.external(1, raw::Op::Read(raw::Read::File { commit: tip, path: b"merged".as_slice().into() })),
        raw::Answer::File(contents)
    );
}

#[test]
fn a_live_catch_up_coalesces_landings_and_a_cancelled_tip_is_not_retried() {
    let mut world = world();
    let (goal, branch, head) = goal(&mut world, GOAL_SPEND);
    let first_tip = main_landing(&mut world, 151, b"first");
    let first = await_catch_up(&mut world, goal.task, 0, MAIN, first_tip);
    main_landing(&mut world, 152, b"second");
    let third_tip = main_landing(&mut world, 153, b"third");
    world.until(Until::Ready);
    assert_eq!(catch_ups(&world, goal.task), [first], "no parallel catch-up");

    land_catch_up(&mut world, first, &branch, head, first_tip);
    let next = await_catch_up(&mut world, goal.task, 1, MAIN, third_tip);
    let job = next_job(&mut world, next);
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(154)),
                sign_in: world.signed_in.expect("owner signed in"),
                key: [154; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: next,
                reason: b"Stop this catch-up".as_slice().into(),
                grace: None,
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    finish_job(&mut world, &job, b"{\"left\":[]}");
    wait_ended(&mut world, next);
    assert!(matches!(
        goal_landing::ended(&world, next).unwrap().phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
    world.until(Until::Ready);
    assert_eq!(catch_ups(&world, goal.task), [first, next], "the cancelled tip is not asked for twice");

    let fourth_tip = main_landing(&mut world, 155, b"fourth");
    let last = await_catch_up(&mut world, goal.task, 2, MAIN, fourth_tip);
    let head = branch_tip(&mut world, &branch);
    let job = next_job(&mut world, last);
    check_job(&world, last, &job, &branch, head, fourth_tip);
    assert_eq!(catch_ups(&world, goal.task), [first, next, last]);
    world.close();
}

fn pause_reads(world: &mut World) {
    world.hold_reads_at_any_step = true;
    world.held_reads = Some(Vec::new());
}

fn take_branch_read(world: &mut World, branch: &[u8]) -> engine::Request {
    for _ in 0..STEPS {
        world.tick();
        let reads = world.held_reads.as_mut().expect("reads paused");
        let index = reads.iter().position(|request| matches!(request,
            engine::Request::Forge { op: skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: name }), .. }
            if name.as_ref() == branch));
        if let Some(index) = index {
            let request = reads.remove(index);
            for pending in world.held_reads.take().expect("reads paused") {
                world.out.push(pending);
            }
            world.hold_reads_at_any_step = false;
            return request;
        }
        // Pass every other read through so only the branch stays paused.
        for pending in std::mem::take(reads) {
            world.out.push(pending);
        }
    }
    panic!("no branch read for {:?}", String::from_utf8_lossy(branch));
}

#[test]
fn catching_up_waits_for_the_branch_making_and_records_its_starting_tip() {
    let mut world = world();
    let change = start(&mut world, 151, b"main-change", 25_000);
    let producer = producer_for(&mut world, change);
    world.held_merge_calls = Some(Vec::new());
    ways::produce(&mut world, change, &producer, &[(b"first", b"New work")], None);
    for _ in 0..STEPS {
        if !world.held_merge_calls.as_ref().unwrap().is_empty() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.held_merge_calls.as_ref().unwrap().len(), 1);

    pause_reads(&mut world);
    let goal = start(&mut world, 150, b"held", GOAL_SPEND);
    let branch = branch(goal, goal);
    let read = take_branch_read(&mut world, &branch);
    world.release_merge_calls();
    ways::landed(&mut world, change);
    let tip = branch_tip(&mut world, MAIN);
    assert!(world.fake.branch(REPO, &branch).is_none());
    assert_eq!(catch_ups(&world, goal), [] as [u64; 0]);
    assert_eq!(forge_hold(&world, &branch).expect("making's hold").caught_up, None);

    world.out.push(read);
    wait_ended(&mut world, change);
    let run = reviews::next_assignment(&mut world, 1);
    assert_eq!(run.task, goal);
    world.until(Until::Ready);
    assert_eq!(branch_tip(&mut world, &branch), tip);
    assert_eq!(forge_hold(&world, &branch).expect("made branch's hold").caught_up, Some(translate::commit(tip)));
    assert_eq!(catch_ups(&world, goal), [] as [u64; 0]);
    world.close();
}

#[test]
fn restart_reads_the_base_and_keeps_a_tip_already_attempted() {
    let mut world = world();
    let (goal, branch, head) = goal(&mut world, GOAL_SPEND);
    world.crash_restart(1);
    world.until(Until::Ready);
    assert!(catch_ups(&world, goal.task).is_empty(), "main has not moved since making");

    let base = fake::advance(&mut world.fake, &world.fake_env, REPO, MAIN, b"first", b"New work", 1)
        .expect("main moved between starts");
    world.crash_restart(2);
    let catch_up = await_catch_up(&mut world, goal.task, 0, MAIN, base);
    land_catch_up(&mut world, catch_up, &branch, head, base);
    world.until(Until::Ready);
    world.crash_restart(3);
    world.until(Until::Ready);
    assert_eq!(catch_ups(&world, goal.task), [catch_up]);
    world.close();
}
