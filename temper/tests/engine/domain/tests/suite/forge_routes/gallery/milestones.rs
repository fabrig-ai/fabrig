//! Milestone gallery stories from a goal's branch to main (temper/docs/design/protocol/way-gallery.md, 5).
use super::{REPO, assert_taken, gallery_world_with};
use crate::forge_routes::{
    StoryLimits, Token, World, approval_identity, engine, forge_top,
    goal_branch::{branch_tip, stock_defaults},
    goal_closer, goal_closes,
    goal_landing::{finish_run, status},
    light_rules::change_row,
    live_task, raw, reviews, tasks, ways,
};
use jig_domain_core::test_access;
use skein_lib::List;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_domain_world::tier_runs::{LANDING_TICKS, until};
use temper_protocol_temper_dir::LANDING_TOML;

const MILESTONE: &[u8] = b"milestone";
const OWNER_WAY: &[u8] = b"owner-approved-milestone";
const MAIN: &[u8] = b"main";
const FIRST_OWNER: u64 = 7;
const SECOND_OWNER: u64 = 8;
const FORGE_BOT: u64 = 1;
const OWNER_ROLE: u32 = 0;
const OWNERS: u32 = 2;
const STRICT_SIGN_OFFS: u32 = 2; // The work's `--approval owner:2`.
const WORKER: Token = Token::new(7);
const START_MILESTONE: u8 = 106;
const ADD_GOAL: u8 = 107;
const DELEGATE_CHANGE: u64 = 109;
// Leave enough of the gathering's budget for the stock coordinator and its change.
const MILESTONE_BUDGET: u64 = 200_000;
const GOAL_BUDGET: u64 = 148_632;
const EXAMPLE: &[u8] = b"examples/second.md";
const CONTENT: &[u8] = b"A second clear example.\n";
// Cover branch/temper/** explicitly; other branches take the deployment and way requirements.
macro_rules! held_branch_landing {
    ($ci:literal) => {
        concat!(
            "\
[[rules]]\n\
pattern = { segments = ['branch', 'temper'], last = 'open', value = '' }\n\
enforce = true\nci = ",
            $ci,
            "\nup_to_date = false\n"
        )
        .as_bytes()
    };
}

const HELD_WITH_CI: &[(&[u8], &[u8])] = &[(LANDING_TOML, held_branch_landing!(true))];

fn milestone_world(way: &[u8], owners: u32) -> World {
    gallery_world_with(
        &[way],
        owners,
        &stock_defaults(),
        StoryLimits { goal_files: HELD_WITH_CI, ..StoryLimits::default() },
    )
}

#[test]
fn milestone_lands_its_goal_branch_whole() {
    let mut world = milestone_world(MILESTONE, 1);
    let landing = begin_landing(&mut world, MILESTONE, None);
    assert_path(&world, &landing, None);
    assert_landed(&mut world, &landing, 0);
    world.close();
}

#[test]
fn milestone_started_with_owner_two_waits_for_both_owners() {
    let mut world = milestone_world(OWNER_WAY, OWNERS);
    let landing = begin_landing(&mut world, OWNER_WAY, Some(STRICT_SIGN_OFFS));
    assert_path(&world, &landing, Some("two of you"));
    assert_waiting(&mut world, &landing, STRICT_SIGN_OFFS, false);
    approval_identity::post_approval_read(&mut world, landing.task, FIRST_OWNER);
    assert_waiting(&mut world, &landing, STRICT_SIGN_OFFS, true);
    approval_identity::post_approval_read(&mut world, landing.task, SECOND_OWNER);
    assert_landed(&mut world, &landing, STRICT_SIGN_OFFS);
    world.close();
}

fn approve_review(world: &mut World, landing: u64, at: usize) {
    let floor = ways::floor_words(world);
    let reviewer = ways::reviewer(world, landing, at, &floor);
    assert!(!matches!(change_row(world, landing).change.state, State::Landed { .. }), "waits for review");
    ways::approve(world, &reviewer);
}

fn wait_for_closer(world: &mut World, task: u64) -> u64 {
    until(world, LANDING_TICKS, "the work made its closer", |world| live_task(world, task).closer.is_some());
    live_task(world, task).closer.expect("the closer")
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
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(world, WORKER, 0, spend, Box::new([]));
    let person = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner sign-in"))
        .expect("owner");
    let mut request = ways::start_request(MILESTONE_BUDGET, b"Polish the examples");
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

    let mut request = ways::start_request(GOAL_BUDGET, b"Polish the second example");
    request.into = Some(root);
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
        tasks::TaskResult::Report { raised: Box::new([]), words: b"The second example is ready.".as_slice().into() },
    );
    let closer = wait_for_closer(world, goal);
    let task = goal_closer::wait_landing(world, closer);
    let row = change_row(world, task);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (branch.as_bytes(), MAIN));
    approve_review(world, task, at);
    Landing { root, person, goal, change, task, main_before }
}

fn start(world: &mut World, key: u8, request: wire::StartWork, expected: &[u8]) -> u64 {
    let outcome = ways::application(world, key, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, ignored, .. } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), expected);
    assert!(ignored.is_empty(), "{ignored:?}");
    task
}

fn delegate_change(world: &mut World, goal: &engine::Assignment, branch: &[u8], call: u64) -> u64 {
    let answer = world.scripted_call(
        goal,
        call,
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
    task
}

fn land_change(world: &mut World, goal: &engine::Assignment, branch: &[u8], review: bool) -> u64 {
    let task = delegate_change(world, goal, branch, DELEGATE_CHANGE);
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
    let path = world.work_path(landing.root, landing.person, None).expect("the milestone's path");
    let mut expected = vec!["draft", "plan", "produce ×n", "check"];
    if sign_off.is_some() {
        expected.push("review");
    }
    expected.extend(["repair", "check", "merge", "catch up", "goal branch", "check", "review"]);
    expected.extend(sign_off);
    expected.extend(["conflict", "resolve", "merge", "main"]);
    assert_eq!(
        path.stops.iter().map(|stop| std::str::from_utf8(&stop.words).expect("stop words")).collect::<Vec<_>>(),
        expected
    );
}

fn assert_waiting(world: &mut World, landing: &Landing, required: u32, starter_signed: bool) {
    assert_approval_wait(world, landing.task, landing.main_before, required, starter_signed.then_some(landing.person));
}

fn assert_approval_wait(world: &mut World, task: u64, main_before: u64, required: u32, signer: Option<u64>) {
    approval_identity::settle(world);
    let waits = world.root.forge().approval_waits(world.env.wall, &world.env.limits.forge);
    let wait = waits.iter().find(|wait| wait.task == task).unwrap_or_else(|| {
        let row = change_row(world, task);
        panic!(
            "the branch landing T{task} awaits approval: {:?}; drift {:?}; CI {:?}; policy {:?}",
            row.change.state, row.drift, row.ci, row.way_policy
        )
    });
    let approval = wait.short.iter().find(|approval| approval.role == OWNER_ROLE).expect("owner approval");
    assert_eq!(approval.required, required);
    let counted: Vec<_> = approval.counted.iter().map(|reviewer| reviewer.person).collect();
    assert_eq!(counted, signer.as_slice());
    assert_eq!(branch_tip(world, MAIN), main_before, "main still waits for an owner's approval");
}

fn assert_landed(world: &mut World, landing: &Landing, signed: u32) {
    ways::landed(world, landing.task);
    goal_closer::wait_ended(world, landing.goal);
    assert_eq!(change_row(world, landing.task).signed.len(), usize::try_from(signed).expect("sign-off count"));
    assert_taken(world, landing.root, landing.person, &[landing.change, landing.task]);
    let main = branch_tip(world, MAIN);
    assert_file(world, main, EXAMPLE, CONTENT);
}

fn assert_file(world: &mut World, commit: u64, path: &[u8], words: &[u8]) {
    assert_eq!(
        world.external(FORGE_BOT, raw::Op::Read(raw::Read::File { commit, path: path.into() })),
        raw::Answer::File(words.into()),
        "{}",
        String::from_utf8_lossy(path),
    );
}
