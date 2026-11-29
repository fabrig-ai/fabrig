//! Milestone gallery stories from a goal's branch to main (temper/docs/design/protocol/way-gallery.md, 5).
use super::{REPO, apply_settings, assert_taken, gallery_world, gallery_world_with_owners};
use crate::forge_routes::{
    Token, World, approval_identity, engine, forge_top,
    goal_branch::branch_tip,
    goal_closer, goal_closes,
    goal_landing::{finish_run, status},
    light_rules::change_row,
    live_task, raw, reviews, tasks, ways,
};
use skein_lib::List;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_domain_world::tier_runs::{LANDING_TICKS, until};

const MILESTONE: &[u8] = b"milestone";
const OWNER_WAY: &[u8] = b"owner-approved-milestone";
const MAIN: &[u8] = b"main";
const FIRST_OWNER: u64 = 7;
const SECOND_OWNER: u64 = 8;
const FORGE_BOT: u64 = 1;
const OWNER_ROLE: u32 = 0;
const OWNERS: u32 = 2;
const DEFAULT_SIGN_OFFS: u32 = 1;
const STRICT_SIGN_OFFS: u32 = 2; // The work's `--approval owner:2`.
const WORKER: Token = Token::new(7);
const START_MILESTONE: u8 = 106;
const ADD_GOAL: u8 = 107;
const DELEGATE_CHANGE: u64 = 109;
// Leave enough of the gathering's budget for the stock coordinator and its change.
const MILESTONE_BUDGET: u64 = 200_000;
const GOAL_BUDGET: u64 = 95_920;
const EXAMPLE: &[u8] = b"examples/second.md";
const CONTENT: &[u8] = b"A second clear example.\n";
// Cover branch/temper/** as well as the world's existing rule for main.
// Goal branches require CI from the floor even though the change recipe does not ask for it.
const GOAL_BRANCH_RULE: &[u8] = br#"{
  "items": [{
    "setting": { "kind": "landing-rule", "project": 1, "number": 2 },
    "set": {
      "pattern": { "segments": ["6272616e6368", "74656d706572"], "last": { "open": "" } },
      "enforce": true, "ci": true, "up_to_date": false, "gates": [], "approvals": []
    }
  }]
}"#;

#[test]
fn milestone_lands_its_goal_branch_whole() {
    let mut world = gallery_world(MILESTONE);
    let landing = begin_landing(&mut world, MILESTONE, None);
    assert_path(&world, &landing, None);
    assert_landed(&mut world, &landing, 0);
    world.close();
}

#[test]
fn owner_approved_milestone_lands_after_one_owner_signs() {
    let mut world = gallery_world_with_owners(OWNER_WAY, OWNERS);
    let landing = begin_landing(&mut world, OWNER_WAY, None);
    assert_path(&world, &landing, Some("one of you"));
    assert_waiting(&mut world, &landing, DEFAULT_SIGN_OFFS, false);
    approval_identity::post_approval_read(&mut world, landing.task, FIRST_OWNER);
    assert_landed(&mut world, &landing, DEFAULT_SIGN_OFFS);
    world.close();
}

#[test]
fn milestone_started_with_owner_two_waits_for_both_owners() {
    let mut world = gallery_world_with_owners(OWNER_WAY, OWNERS);
    let landing = begin_landing(&mut world, OWNER_WAY, Some(STRICT_SIGN_OFFS));
    assert_path(&world, &landing, Some("two of you"));
    assert_waiting(&mut world, &landing, STRICT_SIGN_OFFS, false);
    approval_identity::post_approval_read(&mut world, landing.task, FIRST_OWNER);
    assert_waiting(&mut world, &landing, STRICT_SIGN_OFFS, true);
    approval_identity::post_approval_read(&mut world, landing.task, SECOND_OWNER);
    assert_landed(&mut world, &landing, STRICT_SIGN_OFFS);
    world.close();
}

struct Landing {
    root: u64,
    person: u64,
    goal: u64,
    change: u64,
    task: u64,
    main_before: u64,
}

fn begin_landing(world: &mut World, way: &[u8], approvals: Option<u32>) -> Landing {
    apply_settings(world, GOAL_BRANCH_RULE);
    let spend = world.root.core().authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(world, WORKER, 0, spend, Box::new([]));
    let person = world.root.core().people.sign_in_person(world.signed_in.expect("owner sign-in")).expect("owner");
    let mut request = ways::start_request(wire::Command::Milestone, MILESTONE_BUDGET, b"Polish the examples");
    request.way = Some(way.into());
    request.approvals = approvals.map(|people| {
        List::from_boxed(Box::new([wire::WorkApproval {
            role: OWNER_ROLE,
            people,
            freshness: wire::WorkFreshness::Clean,
        }]))
    });
    let root = start(world, START_MILESTONE, request, way);
    let main_before = branch_tip(world, MAIN);

    let mut request = ways::start_request(wire::Command::Goal, GOAL_BUDGET, b"Polish the second example");
    request.milestone = Some(root);
    let at = world.assigned.len();
    let goal = start(world, ADD_GOAL, request, way);
    let goal_run = reviews::next_assignment(world, at);
    assert_eq!(goal_run.task, goal);
    let branch = format!("temper/{root}/g{goal}");
    let change = land_change(world, &goal_run, branch.as_bytes(), way == OWNER_WAY);
    assert_eq!(branch_tip(world, MAIN), main_before, "the goal's change stays on its branch");
    let tip = branch_tip(world, branch.as_bytes());
    status(world, tip, raw::Check::Passed);

    let at = world.assigned.len();
    finish_run(
        world,
        &goal_run,
        tasks::TaskResult::Report { words: b"The second example is ready.".as_slice().into() },
    );
    until(world, LANDING_TICKS, "the goal made its closer", |world| live_task(world, goal).closer.is_some());
    let closer = live_task(world, goal).closer.expect("the goal's closer");
    let task = goal_closer::wait_landing(world, closer);
    let row = change_row(world, task);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (branch.as_bytes(), MAIN));
    let floor = ways::floor_words(world);
    let reviewer = ways::reviewer(world, task, at, &floor);
    ways::approve(world, &reviewer);
    Landing { root, person, goal, change, task, main_before }
}

fn start(world: &mut World, key: u8, request: wire::StartWork, expected: &[u8]) -> u64 {
    let outcome = ways::application(world, key, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, ignored, .. } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), expected);
    assert!(ignored.is_empty(), "{ignored:?}");
    task
}

fn land_change(world: &mut World, goal: &engine::Assignment, branch: &[u8], review: bool) -> u64 {
    let answer = world.scripted_call(
        goal,
        DELEGATE_CHANGE,
        engine::Tool::Change {
            changes: Box::new([engine::ChangeCall::words(
                b"Revise the example on the goal branch".as_slice().into(),
                Some(REPO.into()),
            )]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("delegate change: {answer:?}") };
    let [change] = made.as_ref() else { panic!("one delegated change: {made:?}") };
    let task = change.task;
    assert_eq!(change_row(world, task).base.as_ref(), branch);
    let producer = reviews::producer_for(world, task);
    let at = world.assigned.len();
    let head = ways::produce(world, task, &producer, &[(EXAMPLE, CONTENT)], raw::Check::Pending);
    until(world, LANDING_TICKS, "the goal branch's floor asks for CI", |world| {
        matches!(change_row(world, task).change.state, State::Checking { .. })
    });
    status(world, head, raw::Check::Passed);
    if review {
        let reviewer = reviews::next_assignment(world, at);
        assert_eq!(live_task(world, reviewer.task).requester, tasks::Party::Task(task));
        ways::approve(world, &reviewer);
    }
    ways::landed(world, task);
    if review {
        let row = change_row(world, task);
        let policy = row.way_policy.expect("the change recipe's rule");
        assert!(
            row.verdicts.iter().any(|verdict| {
                verdict.status == Status::Passed
                    && policy.gate(verdict.number).is_some_and(|gate| gate.name.as_ref() == b"review")
            }),
            "the goal's change passed the way's review"
        );
    }
    task
}

fn assert_path(world: &World, landing: &Landing, sign_off: Option<&str>) {
    let path = world.root.work_path(landing.root, landing.person, None).expect("the milestone's path");
    let mut expected = vec!["draft", "plan", "produce ×n", "check"];
    if sign_off.is_some() {
        expected.push("review");
    }
    expected.extend(["repair", "check", "merge", "goal branch", "check", "review"]);
    expected.extend(sign_off);
    expected.extend(["conflict", "resolve", "merge", "main"]);
    assert_eq!(
        path.stops.iter().map(|stop| std::str::from_utf8(&stop.words).expect("stop words")).collect::<Vec<_>>(),
        expected
    );
}

fn assert_waiting(world: &mut World, landing: &Landing, required: u32, starter_signed: bool) {
    approval_identity::settle(world);
    let waits = world.root.forge().approval_waits(world.env.wall, &world.env.limits.forge);
    let wait = waits.iter().find(|wait| wait.task == landing.task).expect("the branch landing awaits approval");
    let approval = wait.short.iter().find(|approval| approval.role == OWNER_ROLE).expect("owner approval");
    assert_eq!(approval.required, required);
    let counted: Vec<_> = approval.counted.iter().map(|reviewer| reviewer.person).collect();
    assert_eq!(counted, starter_signed.then_some(landing.person).as_slice());
    assert_eq!(branch_tip(world, MAIN), landing.main_before, "main still waits for an owner's approval");
}

fn assert_landed(world: &mut World, landing: &Landing, signed: u32) {
    ways::landed(world, landing.task);
    goal_closer::wait_ended(world, landing.goal);
    assert_eq!(change_row(world, landing.task).signed.len(), usize::try_from(signed).expect("sign-off count"));
    assert_taken(world, landing.root, landing.person, &[landing.change, landing.task]);
    let main = branch_tip(world, MAIN);
    assert_eq!(
        world.external(FORGE_BOT, raw::Op::Read(raw::Read::File { commit: main, path: EXAMPLE.into() })),
        raw::Answer::File(CONTENT.into()),
    );
}
