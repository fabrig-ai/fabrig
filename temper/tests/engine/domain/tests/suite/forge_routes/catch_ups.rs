//! Catch-ups by way (temper/docs/design/domain/forge/updates.md, 1).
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
use engine::WorkCommand;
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

fn world(kind: bool, authority: bool, policy: &str) -> World {
    configured(kind, authority, policy, None, false)
}

fn configured(kind: bool, authority: bool, policy: &str, delegates: Option<u32>, close: bool) -> World {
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
{policy}
gates = []
landing = {{ ci = false, up_to_date = false }}
delegates = {{ change = {{}}, child = {{}} }}
[tasks.child]
executor = {{ agent = "careful" }}
contract = "report"
tracked = true
holds = ["branch"]
into = "parent"
catch_up = "after-each-landing"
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
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    if let Some(delegates) = delegates {
        limits.tasks.delegates = delegates;
    }
    let mut defaults = goal_branch::stock_defaults();
    if !authority {
        without_merge_authority(&mut defaults);
    }
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            goal_closer: true,
            close_job: close.then(|| (Some(b".temper/close".as_slice().into()), true)),
            merge_kind: kind,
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
                gates: Box::new([]),
                approvals: Box::new([]),
            }])),
            ..StoryLimits::default()
        },
    );
    if kind {
        world = world.with_merge_job(b".temper/merge");
    }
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
    let mut jobs = Vec::new();
    if kind {
        jobs.push(protocol::merge_bound());
    }
    if close {
        jobs.push(temper_engine_service_vocabulary::limits::close_bound());
    }
    hello_goal_worker(&mut world, CHANNEL, 0, spend, jobs.into_boxed_slice());
    world
}

fn without_merge_authority(defaults: &mut jig_domain_core::settings::Defaults) {
    let without_merge = |held: &mut authority::Authority| {
        held.delegation.kinds = held
            .delegation
            .kinds
            .iter()
            .copied()
            .filter(|kind| *kind != authority::Executor::Job(forge_top::MERGE_KIND))
            .collect();
    };
    without_merge(&mut defaults.rules.ceiling);
    let policy = &mut defaults.policies.get_mut(&1).expect("stock project policy").policy;
    without_merge(&mut policy.ceiling);
    for role in &mut policy.roles {
        without_merge(&mut role.authority);
    }
}

fn start(world: &mut World, key: u8, command: WorkCommand, way: &[u8], budget: u64) -> u64 {
    let mut call = work::call(command, Some(way));
    call.values.budget = Some(tasks::TemplateBudget::Amount(budget));
    work::started(work::start(world, key, call), way).0
}

fn branch(goal: u64, root: u64) -> Box<[u8]> {
    format!("temper/{root}/g{goal}").into_bytes().into_boxed_slice()
}

fn goal(world: &mut World, budget: u64) -> (engine::Assignment, Box<[u8]>, u64) {
    let at = world.assigned.len();
    let task = start(world, 150, WorkCommand::Goal, b"held", budget);
    let run = reviews::next_assignment(world, at);
    assert_eq!(run.task, task);
    let branch = branch(task, task);
    let head = branch_tip(world, &branch);
    world.until(Until::Ready);
    (run, branch, head)
}

fn main_landing(world: &mut World, key: u8, file: &[u8]) -> u64 {
    let task = start(world, key, WorkCommand::Change, b"main-change", 25_000);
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
            let kind = if tasks::gathering::executor(live_task(world, goal).executor) { "milestone" } else { "goal" };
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
fn landing_makes_a_catch_up_that_merges_into_the_held_branch() {
    let mut world = world(true, true, AFTER_EACH_LANDING);
    let (goal, branch, head) = goal(&mut world, GOAL_SPEND);
    let base = main_landing(&mut world, 151, b"first");
    let catch_up = await_catch_up(&mut world, goal.task, 0, MAIN, base);
    land_catch_up(&mut world, catch_up, &branch, head, base);
    assert_eq!(forge_hold(&world, &branch).expect("held branch").caught_up, Some(translate::commit(base)));
    assert_eq!(catch_ups(&world, goal.task), [catch_up]);
    world.close();
}

#[test]
fn a_live_catch_up_coalesces_landings_and_a_cancelled_tip_is_not_retried() {
    let mut world = world(true, true, AFTER_EACH_LANDING);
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
    let mut world = world(true, true, AFTER_EACH_LANDING);
    let change = start(&mut world, 151, WorkCommand::Change, b"main-change", 25_000);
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
    let goal = start(&mut world, 150, WorkCommand::Goal, b"held", GOAL_SPEND);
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
fn the_holder_with_a_live_closer_is_not_caught_up() {
    let mut world = configured(true, true, AFTER_EACH_LANDING, None, true);
    let (goal, branch, tip) = goal(&mut world, GOAL_SPEND);
    let own_change = delegate_change(&mut world, &goal, 160);
    deliver(&mut world, own_change, b"goal");
    goal_landing::finish_run(
        &mut world,
        &goal,
        tasks::TaskResult::Report { words: b"Finish the goal".as_slice().into() },
    );
    let job = goal_closer::close_job(&mut world);
    let closer = live_task(&world, goal.task).closer.expect("the closer is live");
    main_landing(&mut world, 151, b"first");
    world.until(Until::Ready);
    assert_eq!(live_task(&world, goal.task).closer, Some(closer));
    assert_eq!(catch_ups(&world, goal.task), [] as [u64; 0]);
    assert_eq!(forge_hold(&world, &branch).expect("closing branch's hold").caught_up, Some(translate::commit(tip)));
    assert!(matches!(live_task(&world, job.run.raw()).executor, tasks::Executor::Job { kind: forge_top::CLOSE_KIND }));
    world.close();
}

#[test]
fn a_branch_using_when_needed_or_the_default_is_not_caught_up() {
    for policy in ["catch_up = 'when-needed'", ""] {
        let mut world = world(true, true, policy);
        let (goal, branch, head) = goal(&mut world, GOAL_SPEND);
        main_landing(&mut world, 151, b"first");
        world.until(Until::Ready);
        assert_eq!(branch_tip(&mut world, &branch), head);
        assert!(catch_ups(&world, goal.task).is_empty(), "{policy}");
        world.close();
    }
}

fn assert_refused(world: &mut World, goal: u64, branch: &[u8], tip: u64, why: &str) {
    for _ in 0..STEPS {
        if forge_hold(world, branch).is_some_and(|hold| hold.caught_up == Some(translate::commit(tip))) {
            break;
        }
        world.tick();
    }
    let branch_text = String::from_utf8_lossy(branch);
    let facts = std::iter::from_fn(|| world.root.pop_fact())
        .filter_map(|fact| match fact {
            engine::Fact::ForgeTable { words } => Some(String::from_utf8(words.to_vec()).expect("diagnostic text")),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        facts.iter().filter(|words| words.contains(branch_text.as_ref()) && words.contains(why)).count(),
        1,
        "asking at tip {tip} for {why}: {facts:?}; made {:?}",
        catch_ups(world, goal)
    );
    assert_eq!(forge_hold(world, branch).expect("held branch").caught_up, Some(translate::commit(tip)));
    assert_eq!(catch_ups(world, goal), [] as [u64; 0]);
    assert!(live_task(world, goal).placed.is_none());
    assert!(!world.store.rows.values().any(|record| matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) if matches!(row.phase, tasks::Phase::Held { .. }))));
}

#[test]
fn a_missing_merge_kind_or_authority_is_logged_once_per_tip_without_a_hold() {
    for (kind, authority, why) in
        [(false, true, "declares no merge job kind"), (true, false, "does not delegate to the merge job")]
    {
        let mut world = world(kind, authority, AFTER_EACH_LANDING);
        let (goal, branch, _) = goal(&mut world, GOAL_SPEND);
        for (key, path) in [(151, b"first".as_slice()), (152, b"second".as_slice())] {
            let tip = main_landing(&mut world, key, path);
            assert_refused(&mut world, goal.task, &branch, tip, why);
        }
        world.close();
    }
}

fn delegate_change(world: &mut World, holder: &engine::Assignment, call: u64) -> u64 {
    let result = world.scripted_call(
        holder,
        call,
        engine::Tool::Change {
            changes: Box::new([engine::ChangeCall::words(
                b"Work into this branch".as_slice().into(),
                Some(REPO.into()),
            )]),
        },
    );
    let engine::CallAnswer::Delegated(made) = result else { panic!("make sibling change: {result:?}") };
    made[0].task
}

#[test]
fn jig_refusing_room_leaves_no_hold_and_the_next_tip_asks_again() {
    let mut world = configured(true, true, AFTER_EACH_LANDING, Some(1), false);
    let (goal, branch, _) = goal(&mut world, GOAL_SPEND);
    let taking_room = delegate_change(&mut world, &goal, 160);
    let tip = main_landing(&mut world, 151, b"first");
    assert_refused(&mut world, goal.task, &branch, tip, "Refused: delegates");
    deliver(&mut world, taking_room, b"goal");
    let head = branch_tip(&mut world, &branch);
    let next = main_landing(&mut world, 152, b"second");
    let catch_up = await_catch_up(&mut world, goal.task, 0, MAIN, next);
    land_catch_up(&mut world, catch_up, &branch, head, next);
    world.close();
}

#[test]
fn a_catch_up_reserves_the_smaller_of_the_seed_and_the_holders_available_budget() {
    let mut world = world(true, true, AFTER_EACH_LANDING);
    let (goal, branch, head) = goal(&mut world, GOAL_SPEND);
    let seed = test_access::core(world.root.test_engine()).connector_repair_authority(1).unwrap().budget.spend;
    let numbers = live_task(&world, goal.task).numbers;
    let available = numbers.budget - numbers.spent - numbers.spent_below - numbers.reserved;
    let tip = main_landing(&mut world, 151, b"first");
    let catch_up = await_catch_up(&mut world, goal.task, 0, MAIN, tip);
    let row = live_task(&world, catch_up);
    assert_eq!(row.funder, tasks::Funder::Task(goal.task));
    assert_eq!(row.numbers.budget, seed.min(available));
    land_catch_up(&mut world, catch_up, &branch, head, tip);
    world.close();
}

#[test]
fn restart_reads_the_base_and_keeps_a_tip_already_attempted() {
    let mut world = world(true, true, AFTER_EACH_LANDING);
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

#[test]
fn a_sibling_landing_into_the_parent_catches_up_the_childs_branch() {
    let mut world = world(true, true, "");
    let (parent, base_branch, _) = goal(&mut world, GOAL_SPEND);
    let at = world.assigned.len();
    let child = world.scripted_call(
        &parent,
        159,
        engine::Tool::Goal {
            work: engine::RoleWork::default(),
            words: b"Take part of the parent's work".as_slice().into(),
            recipe: Some(b"child".as_slice().into()),
            advisor: false,
            agree: false,
        },
    );
    let engine::CallAnswer::Delegated(made) = child else { panic!("make child goal: {child:?}") };
    let child = reviews::next_assignment(&mut world, at);
    assert_eq!(child.task, made[0].task);
    let branch = branch(child.task, parent.task);
    let head = branch_tip(&mut world, &branch);
    let sibling = delegate_change(&mut world, &parent, 160);
    deliver(&mut world, sibling, b"sibling");
    let base = branch_tip(&mut world, &base_branch);
    let catch_up = await_catch_up(&mut world, child.task, 0, &base_branch, base);
    land_catch_up(&mut world, catch_up, &branch, head, base);
    assert_eq!(catch_ups(&world, child.task), [catch_up]);
    world.close();
}
