//! A goal's two landing branches under the stock (temper/docs/design/domain/forge/change/direct.md, 9).
use super::goal_branch::{self, branch_tip, stock_defaults};
use super::goal_landing::{mine, row, status};
use super::*;
use skein_forge::api;
use temper_engine_domain_forge_change::{State, Way};
use temper_engine_domain_world::{forge_routes::box_limits, starting};
use temper_engine_service_vocabulary::limits::land_bound;
use temper_protocol_worker_wire::v1;
use v1::Record as _;

const PROJECT: u32 = 1;
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const CHANNEL: Token = Token::new(7);
const FIRST: &[u8] = b"first.md";
const SECOND: &[u8] = b"second.md";
const GOAL_PULLS: &[u8] = br#"[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = true
"#;
const TURN: &[u8] = b"[landing]\nby = 'turn'\nbatch = 2\n";
const CHECK_TIME: Duration = Duration::from_secs(30);

fn project(way: Way, file: Option<&[u8]>) -> (World, engine::Assignment, Box<[u8]>) {
    let defaults = stock_defaults();
    let model = stock::box_model();
    let limits = box_limits();
    let timing = StoryLimits {
        omit_landing_fixture: true,
        land_job: true,
        batch: Some(2),
        forge_commits: Some(32),
        landing_gate_latency: Some(CHECK_TIME),
        landing_deployment: Some(Box::new([])),
        ..StoryLimits::default()
    };
    let mut world = match way {
        Way::Turn => World::configured_stock_turn_with(&defaults, &model, &limits, timing),
        Way::Queue => World::configured_stock_limits_with(&defaults, &model, &limits, timing),
    };
    if let Some(file) = file {
        world.configure_home_landing_file(PROJECT, file);
    } else {
        let tip = branch_tip(&mut world, MAIN);
        let home = world.fake.object(tip).expect("initial home commit");
        assert!(home.tree.iter().all(|(path, _)| !path.starts_with(b".temper/")));
    }
    let mut world = starting::adopted(world);
    assert_eq!(world.root.forge().landing_way(PROJECT), way);
    let prepare = protocol::prepare_bound();
    goal_closes::hello_goal_worker(
        &mut world,
        CHANNEL,
        0,
        defaults.rules.maximum_run_spend,
        Box::new([prepare, land_bound()]),
    );
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::stock_request());
    let branch = goal_branch::goal_branch(goal.task);
    world.forge_reads = Some(Vec::new());
    (world, goal, branch)
}

struct Member {
    task: u64,
    head: u64,
    branch: Box<[u8]>,
}

fn produce(world: &mut World, goal: &engine::Assignment, call: u64, file: &[u8]) -> Member {
    let Some(engine::CallAnswer::Delegated(changes)) = mine(world, goal, call, br#"{"words":"Add an example"}"#) else {
        panic!("the goal delegates via its change recipe: {:?}", world.call_errors);
    };
    let [change] = changes.as_ref() else { panic!("one change") };
    let task = change.task;
    let row = row(world, task);
    assert_eq!(row.base, goal_branch::goal_branch(goal.task));
    let producer = questions::next_producer(world, task);
    let tip = branch_tip(world, &row.base);
    let head = early_start::push(world, &producer, tip, file);
    goal_landing::report_produced_change(world, &producer);
    Member { task, head, branch: row.branch }
}

fn member_commit(world: &World, member: &Member, goal: u64, parent: u64, commit: u64) {
    let object = world.fake.object(commit).expect("member's landed commit");
    assert_eq!((object.parent, object.merge_parent), (Some(parent), None), "a squash onto the goal branch");
    let message = std::str::from_utf8(&object.message).expect("member message is UTF-8");
    let head = forge_top::commit_text(&translate::commit(member.head));
    for trailer in [
        format!("Change: {}", member.task),
        format!("Head: {}", std::str::from_utf8(&head).expect("head is hexadecimal")),
        format!("Goal: {goal}"),
    ] {
        assert!(message.lines().any(|line| line == trailer), "missing {trailer}: {message}");
    }
    assert!(!message.lines().any(|line| line.starts_with("Pull-request:")), "{message}");
}

fn direct_member_landed(world: &mut World, member: &Member, goal: u64, parent: u64, commit: u64) {
    direct_change::assert_landed_result(world, member.task, &translate::commit(commit), "squashed");
    assert_eq!(row(world, member.task).pull, None);
    assert_eq!(
        world.fake.inspect(
            &world.fake_env.limits,
            REPO,
            &raw::Read::PullFor { head: member.branch.clone(), base: goal_branch::goal_branch(goal) },
        ),
        Err(raw::Error::Missing(raw::What::Pull)),
        "neither an open nor a closed pull exists for the member",
    );
    member_commit(world, member, goal, parent, commit);
}

fn queue_member(world: &mut World, member: &Member, goal: u64, branch: &[u8]) -> u64 {
    assert!(row(world, member.task).direct, "the stock routes the member without a pull");
    let parent = branch_tip(world, branch);
    let job = merge_job::next_job(world, member.task, false);
    assert_eq!(job.kind.0, forge_top::LAND_KIND);
    let request = forge_top::jobs::land_request(&job.spec).expect("leased land request");
    assert_eq!(request.branch.as_ref(), branch);
    assert_eq!(request.tip, translate::commit(parent));
    let v1::Land::Member(spec) = request.land else { panic!("land requests the member") };
    assert_eq!(spec.change, member.task);
    assert_eq!(spec.head, translate::commit(member.head));
    assert_eq!(spec.combine, v1::LandCombine::Squash);
    let files =
        forge_world::landings::stack_files(&world.fake, parent, member.head, world.fake_env.limits.limits.commits);
    let commit = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(parent), None, files, &spec.squash)
        .expect("the scripted land job squashes the member");
    world.job_push(CHANNEL, &job, branch, commit, 2);
    let answer = v1::LandAnswer::Landed(v1::Commit { commit: translate::commit(commit) });
    merge_job::finish_job(world, &job, &answer.encode(&v1::CEILINGS).expect("bounded land result"));
    direct_member_landed(world, member, goal, parent, commit);
    assert_eq!(branch_tip(world, branch), commit);
    commit
}

fn no_pulls_or_ci(world: &World) {
    assert!(
        world.writes.iter().all(|write| !matches!(write, api::Write::OpenPull { .. } | api::Write::Dispatch { .. }))
    );
    let reads = world.forge_reads.as_ref().expect("recording forge reads");
    for (_, read) in reads {
        assert!(
            !matches!(
                read,
                api::Read::Pull { ci: true, .. }
                    | api::Read::Statuses { .. }
                    | api::Read::Checks { .. }
                    | api::Read::Runs { .. }
                    | api::Read::Run { .. }
                    | api::Read::JobState { .. }
            ),
            "unexpected CI read: {read:?}"
        );
    }
}

fn goal_pull_head(world: &World, branch: &[u8], members: [u64; 2]) -> raw::Pull {
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write,
                api::Write::OpenPull { head, base, .. } if head.as_ref() == branch && base.as_ref() == MAIN
            ))
            .count(),
        1,
        "one pull request takes the goal itself into main",
    );
    let Ok(raw::Answer::Pull(pull)) = world.fake.inspect(
        &world.fake_env.limits,
        REPO,
        &raw::Read::PullFor { head: branch.into(), base: MAIN.into() },
    ) else {
        panic!("the goal's pull request to main");
    };
    assert_eq!(pull.commit, members[1]);
    for member in members {
        assert!(world.fake.is_ancestor(member, pull.commit), "the pull's head holds member {member}");
    }
    pull
}

fn assert_main_tree(world: &mut World) {
    let tip = branch_tip(world, MAIN);
    let object = world.fake.object(tip).expect("main's landed tree");
    for path in [FIRST, SECOND] {
        assert_eq!(object.tree.get(path).map(AsRef::as_ref), Some(b"added".as_slice()), "{path:?}");
    }
}

#[test]
fn a_stock_goal_squashes_two_changes_in_queue_then_merges_through_ci() {
    let (mut world, goal, branch) = project(Way::Queue, None);
    let before = branch_tip(&mut world, MAIN);
    let members = [(94, FIRST), (95, SECOND)].map(|(call, file)| {
        let member = produce(&mut world, &goal, call, file);
        queue_member(&mut world, &member, goal.task, &branch)
    });
    no_pulls_or_ci(&world);
    assert_eq!(branch_tip(&mut world, MAIN), before);
    status(&mut world, members[1], raw::Check::Pending);
    let landing = goal_closer::start_landing(&mut world, &goal);
    goal_landing::wait_checking(&mut world, landing, members[1]);
    assert_eq!(goal_pull_head(&world, &branch, members).state, raw::State::Open);
    assert_eq!(branch_tip(&mut world, MAIN), before, "main waits for CI");
    goal_landing::assert_landing_at(&mut world, landing, members[1]);
    goal_closer::wait_ended(&mut world, goal.task);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::OpenPull { .. })).count(), 1);
    assert_main_tree(&mut world);
    world.close();
}

#[test]
fn a_stock_goal_squashes_two_changes_in_one_direct_turn_then_lands_main() {
    let (mut world, goal, branch) = project(Way::Turn, Some(TURN));
    let before = branch_tip(&mut world, MAIN);
    world.root.hold_landings(true);
    let members = [(94, FIRST), (95, SECOND)].map(|(call, file)| {
        let member = produce(&mut world, &goal, call, file);
        assert!(row(&world, member.task).direct, "the stock routes the member without a pull");
        direct_change::state(&mut world, member.task, |state| matches!(state, State::Ready { .. }));
        member
    });
    world.release_landings();
    let (job, request, landing) = direct_turn::land_job(&mut world);
    let train = world.root.forge().landing(landing).expect("the direct landing");
    assert!(train.direct);
    assert_eq!(train.landing.round.pull, None);
    let [first, second] = train.landing.members.as_ref() else { panic!("both changes land in one turn") };
    assert_eq!([first.change, second.change], members.each_ref().map(|member| member.task));
    let commits = [first, second].map(|member| {
        fake::commit_count(&member.candidate.expect("proved member prefix")).expect("the prefix's fake commit")
    });
    assert_eq!(request.branch, branch);
    assert_eq!(request.tip, translate::commit(before));
    assert_eq!(request.land, v1::Land::Commit(v1::Commit { commit: translate::commit(commits[1]) }));
    direct_turn::move_train(&mut world, &job, &branch, commits[1]);
    for ((member, commit), parent) in members.iter().zip(commits).zip([before, commits[0]]) {
        direct_member_landed(&mut world, member, goal.task, parent, commit);
    }
    assert_eq!(branch_tip(&mut world, &branch), commits[1]);
    no_pulls_or_ci(&world);
    assert_eq!(branch_tip(&mut world, MAIN), before);

    let landing = goal_closer::start_landing(&mut world, &goal);
    super::ways::until(&mut world, "main's turn dispatches CI", |world| {
        world.writes.iter().any(|write| matches!(write, api::Write::Dispatch { .. })).then_some(())
    });
    assert_eq!(branch_tip(&mut world, MAIN), before, "main waits for CI");
    assert_eq!(goal_pull_head(&world, &branch, commits).state, raw::State::Open);
    goal_closer::wait_ended(&mut world, landing);
    goal_closer::wait_ended(&mut world, goal.task);
    assert!(goal_pull_head(&world, &branch, commits).merged.is_some());
    assert_main_tree(&mut world);
    world.close();
}

#[test]
fn a_home_rule_keeps_a_pull_for_each_goal_change() {
    let (mut world, goal, branch) = project(Way::Queue, Some(GOAL_PULLS));
    let before = branch_tip(&mut world, &branch);
    let mut parent = before;
    for (call, file) in [(94, FIRST), (95, SECOND)] {
        let member = produce(&mut world, &goal, call, file);
        assert!(!row(&world, member.task).direct, "the home rule routes the member through a pull");
        let landed = prepared_landing::landed(&mut world, member.task);
        let number = landed.pull.expect("the home rule keeps the member's pull request");
        let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
            panic!("the member's pull is kept on the forge")
        };
        assert_eq!((pull.head, pull.base, pull.commit), (member.branch, branch.clone(), member.head));
        let commit = pull.merged.expect("the pull request landed");
        let tip = branch_tip(&mut world, &branch);
        assert_eq!(tip, commit);
        assert_ne!(tip, parent);
        parent = tip;
    }
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::OpenPull { .. })).count(), 2);
    assert_eq!(branch_tip(&mut world, MAIN), before);
    world.close();
}
