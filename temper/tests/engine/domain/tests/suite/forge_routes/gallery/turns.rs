//! The hotfix and night-batch gallery ways under turn (temper/docs/design/protocol/way-gallery.md, 5).
use super::{REPO, approve_stock_named_review, assert_taken, gallery_world_with};
use crate::forge_routes::{
    StoryLimits, Token, World, decided, engine, fake, forge_top,
    goal_branch::stock_defaults,
    goal_closer, goal_closes,
    goal_landing::finish_run,
    landing::{landing_rows, prepare_bound, restarts as landing_restarts},
    light_rules::change_row,
    live_task, reviews, tasks, walking, ways,
};
use jig_domain_core::test_access;
use skein_forge::api;
use skein_lib::{Duration, Wall};
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::State;
use temper_protocol_reaches::{Class, Kind};

const HOTFIX: &[u8] = b"hotfix";
const NIGHT_BATCH: &[u8] = b"night-batch";
const HAND: &[u8] = b"change";
const MAIN: &[u8] = b"main";
const CHANGE_BUDGET: u64 = 95_000;
const GOAL_BUDGET: u64 = 148_632;
const NIGHT_TURN: u16 = 4;
const STAGING_TICKS: u32 = 256;
const TURN_TICKS: u32 = 1800;
const CONTENT: &[u8] = b"A clearer example.\n";

#[test]
fn hotfix_overtakes_older_ready_work_and_decides_implementation() {
    const GOAL_PRIORITY: u32 = 70; // The other work's explicit `goal start --priority`.
    let mut world = turn_world(&[HOTFIX], 1);
    let owner = owner(&world);
    let goal = walking::goal(
        &mut world,
        101,
        b"Improve the older example",
        jig_test_profile::fixtures::Goal { budget: GOAL_BUDGET, priority: GOAL_PRIORITY, deadline: None },
    );
    assert_eq!(live_task(&world, goal.task).tracked, Some(GOAL_PRIORITY));

    world.root.hold_landings(true);
    let older = delegate_change(&mut world, &goal, 202, b"Improve the older example");
    let producer = reviews::producer_for(&mut world, older);
    produce_and_review(&mut world, older, &producer, b"examples/old.md");
    let first = ready_since(&mut world, older);
    let row = change_row(&world, older);
    assert_eq!(row.goal, Some(goal.task));
    assert_eq!(row.priority, i32::try_from(GOAL_PRIORITY).expect("goal priority"));
    let change = start_change(&mut world, 103, HOTFIX, b"Fix the broken example now");
    let producer = reviews::producer_for(&mut world, change);
    let reach = decided::reach(Kind::Implementation, Class::Decide, false);
    assert_eq!(
        world.scripted_call(&producer, 104, decided::tool(Kind::Implementation)),
        engine::CallAnswer::Decided { took: Some(b"Small".as_slice().into()), reach: Some(reach), feedback: None },
    );
    let decisions = decided::rows(&world);
    let [decision] = decisions.as_slice() else { panic!("one decision: {decisions:?}") };
    assert_eq!((decision.party, decision.task, decision.reach, decision.took), (owner, producer.task, reach, Some(0)));

    produce_and_review(&mut world, change, &producer, b"examples/urgent.md");
    assert!(ready_since(&mut world, change) > first, "hotfix became ready later");
    assert_eq!(ready_since(&mut world, older), first, "the earlier change still waits");
    assert!(world.env.wall.as_nanos() - first.as_nanos() < world.env.limits.forge.queue_window.as_nanos());
    assert_eq!(main_turns(&world), [] as [&forge_top::LandingRow; 0], "no main turn while forming is held");
    world.release_landings();
    ways::landed(&mut world, change);
    assert_taken(&world, change, owner, &[change]);
    assert!(
        matches!(change_row(&world, older).change.state, State::Ready { .. }),
        "hotfix lands before the older change"
    );
    ways::landed(&mut world, older);
    assert_turns(&mut world, &[&[change], &[older]]);
    let row = change_row(&world, change);
    assert_eq!(row.priority, 0);
    assert_eq!(row.way_policy.expect("hotfix rule").priority, Some(0));
    world.close();
}

#[test]
fn night_batch_squashes_four_whole_goals_and_stops_at_hand_it_over() {
    let mut world = turn_world(&[NIGHT_BATCH, HAND], NIGHT_TURN);
    let owner = owner(&world);
    let first = gathering(&mut world, 101, NIGHT_BATCH, NIGHT_TURN);
    let goals =
        [(102, b"examples/a.md".as_slice()), (103, b"examples/b.md"), (104, b"examples/c.md"), (105, b"examples/d.md")]
            .map(|(key, file)| build_goal(&mut world, first, key, file));
    let base = branch_tip(&world, MAIN);
    let branches = goals.each_ref().map(|goal| open_goal_branch(&mut world, goal));
    // The floor reviews hold the pull requests until all four closers have offered their branches.
    world.root.hold_landings(true);
    let batch = branches.map(|(change, review)| approve_and_wait(&mut world, change, &review));
    assert_eq!(main_turns(&world), [] as [&forge_top::LandingRow; 0], "no main turn while forming is held");
    let writes = world.writes.len();
    world.release_landings();
    assert_turns(&mut world, &[&batch]);
    let main_moves = world.writes[writes..]
        .iter()
        .filter(|write| matches!(write, api::Write::Merge { how: api::MergeHow::FastForwardOnly, .. }));
    assert_eq!(main_moves.count(), 1, "all four branches land in one main move");
    assert_squashed(&world, base, &goals);
    for (goal, change) in goals.iter().zip(batch) {
        goal_closer::wait_ended(&mut world, goal.run.task);
        assert_taken(&world, first, owner, &[goal.change, change]);
    }

    // A, B, Change, D: the incompatible change must stop packing, not get skipped.
    let second = gathering(&mut world, 106, NIGHT_BATCH, NIGHT_TURN - 1);
    let [a, b, d] = [(107, b"examples/e.md".as_slice()), (108, b"examples/f.md"), (109, b"examples/g.md")]
        .map(|(key, file)| build_goal(&mut world, second, key, file));
    let [a_branch, b_branch, (last, last_review)] = [&a, &b, &d].map(|goal| open_goal_branch(&mut world, goal));
    world.root.hold_landings(true);
    let first_two = [a_branch, b_branch].map(|(change, review)| approve_and_wait(&mut world, change, &review));
    // Let the first two wait a queue window so the third slot is Change's,
    // without editing its priority or any of the ways' priorities.
    world.advance_to(world.env.now.saturating_add(world.env.limits.forge.queue_window));
    let hand = start_change(&mut world, 110, HAND, b"Fix an unrelated example");
    let producer = reviews::producer_for(&mut world, hand);
    produce_and_review(&mut world, hand, &producer, b"examples/hand.md");
    approve_stock_named_review(&mut world, hand);
    let hand_ready = ready_since(&mut world, hand);
    approve_and_wait(&mut world, last, &last_review);
    assert!(ready_since(&mut world, last) > hand_ready);
    assert_eq!(main_turns(&world).len(), 1, "all four wait for the next turn");
    world.release_landings();
    let expected: &[&[u64]] = &[&batch, &first_two, &[hand], &[last]];
    for _ in 0..TURN_TICKS {
        assert_packing(&world, expected);
        if world.store.change_hot(hand).is_some_and(|row| matches!(row.change.state, State::Landed { .. })) {
            break;
        }
        landing_restarts::tick(&mut world);
    }
    assert!(matches!(change_row(&world, hand).change.state, State::Landed { .. }));
    assert_taken(&world, hand, owner, &[hand]);
    assert_turns(&mut world, expected);
    for (goal, change) in [a, b, d].iter().zip(first_two.into_iter().chain([last])) {
        goal_closer::wait_ended(&mut world, goal.run.task);
        assert_taken(&world, second, owner, &[goal.change, change]);
    }
    world.close();
}

fn turn_world(names: &[&[u8]], batch: u16) -> World {
    const SLOTS: u32 = 5; // The four goal runs and one producer.
    let mut defaults = stock_defaults();
    let policy = &mut defaults.policies.get_mut(&1).expect("project policy").policy;
    let owner_spend = &mut policy.roles[0].authority.budget.spend;
    *owner_spend = (*owner_spend).max(u64::from(batch) * GOAL_BUDGET);
    let mut world = gallery_world_with(
        names,
        1,
        &defaults,
        StoryLimits {
            turn: true,
            goal_files: if names == [HOTFIX] { temper_engine_domain_world::starting::MAIN_GOAL } else { &[] },
            batch: Some(batch),
            slots: Some(SLOTS),
            forge_commits: Some(40), // Two rounds of goal edits, branch landings and main prefixes.
            forge_branches: Some(20), // Goal branches, child heads and turn prefixes coexist.
            forge_statuses: Some(16), // CI on child heads, goal branches and main candidates.
            forge_peer_calls: Some(8), // Forge reads can overlap a worker's CI status write.
            // The train's pull describes every member, not just one issue.
            forge_body_bytes: Some(temper_engine_domain_world::forge_routes::box_limits().forge.client.op_bytes),
            ..StoryLimits::default()
        },
    );
    // The stories schedule the readiness order, not peer latency.
    world.fake_env.limits.latency_min = Duration::ZERO;
    world.fake_env.limits.latency_max = Duration::ZERO;
    world.fake_env.limits.settle_min = Duration::ZERO;
    world.fake_env.limits.settle_max = Duration::ZERO;
    world.pace_forge_resume_on_tick();
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker_with_slots(&mut world, Token::new(7), 0, spend, Box::new([prepare_bound()]), SLOTS);
    world
}

fn owner(world: &World) -> u64 {
    test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner sign-in"))
        .expect("owner")
}

fn start(world: &mut World, key: u8, request: wire::StartWork, expected: &[u8]) -> u64 {
    let outcome = ways::application(world, key, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, source, ignored } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), expected);
    assert!(source.starts_with(b"org/repo at ") && ignored.is_empty(), "{source:?}, {ignored:?}");
    task
}

fn gathering(world: &mut World, key: u8, way: &[u8], goals: u16) -> u64 {
    let mut request = ways::start_request(u64::from(goals) * GOAL_BUDGET, b"Polish the examples");
    request.way = Some(way.into());
    start(world, key, request, way)
}

fn start_change(world: &mut World, key: u8, way: &[u8], words: &[u8]) -> u64 {
    let mut request = ways::start_request(CHANGE_BUDGET, words);
    request.way = Some(way.into());
    start(world, key, request, way)
}

struct Goal {
    run: engine::Assignment,
    change: u64,
    branch: String,
    file: &'static [u8],
}

fn build_goal(world: &mut World, gathering: u64, key: u8, file: &'static [u8]) -> Goal {
    let mut request = ways::start_request(GOAL_BUDGET, b"Polish one example");
    request.into = Some(gathering);
    let at = world.assigned.len();
    let goal = start(world, key, request, NIGHT_BATCH);
    let run = reviews::next_assignment(world, at);
    assert_eq!(run.task, goal);
    let change = delegate_change(world, &run, u64::from(key) + 100, b"Polish the example");
    let branch = format!("temper/{gathering}/g{goal}");
    let producer = reviews::producer_for(world, change);
    assert_eq!(change_row(world, change).base.as_ref(), branch.as_bytes());
    let main_before = branch_tip(world, MAIN);
    ways::produce(world, change, &producer, &[(file, CONTENT)], None);
    ways::landed(world, change);
    assert_eq!(branch_tip(world, MAIN), main_before, "the change only lands in its goal's branch");
    assert_file(world, branch_tip(world, branch.as_bytes()), file);
    Goal { run, change, branch, file }
}

fn delegate_change(world: &mut World, run: &engine::Assignment, call: u64, words: &[u8]) -> u64 {
    let answer = world.scripted_call(
        run,
        call,
        engine::Tool::Change { changes: Box::new([engine::ChangeCall::words(words.into(), Some(REPO.into()))]) },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("delegate change: {answer:?}") };
    let [made] = made.as_ref() else { panic!("one delegated change: {made:?}") };
    made.task
}

fn open_goal_branch(world: &mut World, goal: &Goal) -> (u64, engine::Assignment) {
    let at = world.assigned.len();
    finish_run(
        world,
        &goal.run,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"The example is ready.".as_slice().into() },
    );
    for _ in 0..STAGING_TICKS {
        if live_task(world, goal.run.task).closer.is_some() {
            break;
        }
        world.tick();
    }
    let closer = live_task(world, goal.run.task).closer.expect("goal closer");
    let change = goal_closer::wait_landing(world, closer);
    let row = change_row(world, change);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (goal.branch.as_bytes(), MAIN));
    let floor = ways::floor_words(world);
    (change, ways::reviewer(world, change, at, &floor))
}

fn approve_and_wait(world: &mut World, change: u64, review: &engine::Assignment) -> u64 {
    ways::approve(world, review);
    ready_since(world, change);
    change
}

fn produce_and_review(world: &mut World, change: u64, producer: &engine::Assignment, file: &[u8]) {
    let at = world.assigned.len();
    ways::produce(world, change, producer, &[(file, CONTENT)], None);
    let floor = ways::floor_words(world);
    let reviewer = ways::reviewer(world, change, at, &floor);
    ways::approve(world, &reviewer);
}

fn ready_since(world: &mut World, change: u64) -> Wall {
    for _ in 0..STAGING_TICKS {
        if let Some(row) = world.store.change_hot(change)
            && matches!(row.change.state, State::Ready { .. })
        {
            return row.change.ready_since.expect("first ready time");
        }
        world.tick();
    }
    panic!("T{change} not ready: {:?}", change_row(world, change));
}

fn main_turns(world: &World) -> Vec<&forge_top::LandingRow> {
    landing_rows(world).into_iter().filter(|row| row.landing.branch.as_ref() == MAIN).collect()
}

fn assert_turns(world: &mut World, expected: &[&[u64]]) {
    for _ in 0..TURN_TICKS {
        if assert_packing(world, expected) {
            return;
        }
        landing_restarts::tick(world);
    }
    panic!("main turns did not land: {:?}", main_turns(world));
}

fn assert_packing(world: &World, expected: &[&[u64]]) -> bool {
    let turns = main_turns(world);
    assert!(turns.len() <= expected.len(), "extra main turns: {turns:?}");
    for (row, tasks) in turns.iter().zip(expected) {
        let members = || row.landing.members.iter().map(|member| member.change);
        assert!(
            members().eq(tasks.iter().copied()),
            "main turn members: {:?} != {tasks:?}",
            members().collect::<Vec<_>>()
        );
    }
    turns.len() == expected.len() && turns.iter().all(|row| row.landing.phase == forge_top::LandingPhase::Landed)
}

fn assert_squashed(world: &World, mut parent: u64, goals: &[Goal; 4]) {
    let row = main_turns(world)[0];
    for (goal, member) in goals.iter().zip(&row.landing.members) {
        assert_eq!(member.combined, Some(forge_top::LandingCombine::Squash));
        let tip = fake::commit_count(&member.landed.expect("landed prefix")).expect("fake commit");
        let commit = world.fake.object(tip).expect("landed squash");
        assert_eq!((commit.parent, commit.merge_parent), (Some(parent), None));
        assert_eq!(change_row(world, member.change).branch.as_ref(), goal.branch.as_bytes());
        assert_file(world, tip, goal.file);
        parent = tip;
    }
    assert_eq!(branch_tip(world, MAIN), parent);
    for goal in goals {
        assert_file(world, parent, goal.file);
    }
}

fn branch_tip(world: &World, branch: &[u8]) -> u64 {
    world.fake.branch(REPO, branch).expect("branch tip")
}

fn assert_file(world: &World, commit: u64, file: &[u8]) {
    let tree = &world.fake.object(commit).expect("landed commit").tree;
    assert_eq!(tree.get(file).map(AsRef::as_ref), Some(CONTENT));
}
