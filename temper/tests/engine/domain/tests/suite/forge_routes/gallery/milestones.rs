//! Milestone gallery stories from a goal's branch to main (temper/docs/design/protocol/way-gallery.md, 5).
use super::{PROJECT, REPO, Step, approve_stock_named_review, assert_path_taken, assert_taken, gallery_world_with};
use crate::forge_routes::{
    StoryLimits, Token, World, approval_identity, catch_up, engine, forge_top,
    goal_branch::{branch_tip, stock_defaults},
    goal_closer, goal_closes,
    goal_landing::{finish_run, status},
    light_rules::change_row,
    live_task,
    merge_job::{Writer, push_merge_tree},
    milestone_branch, milestones, people, protocol, raw, reviews, tasks, translate, ways,
};
use jig_domain_core::test_access;
use skein_lib::List;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_domain_world::tier_runs::{LANDING_TICKS, change_state, until};
use temper_protocol_temper_dir::LANDING_TOML;

const MILESTONE: &[u8] = b"milestone";
const OWNER_WAY: &[u8] = b"owner-approved-milestone";
const ONE_LANDING: &[u8] = b"one-landing-milestone";
const HAND_IT_OVER: &[u8] = b"change";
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
const HELD_WITHOUT_CI: &[(&[u8], &[u8])] = &[(LANDING_TOML, held_branch_landing!(false))];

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
fn owner_approved_milestone_lands_after_one_owner_signs() {
    let mut world = milestone_world(OWNER_WAY, OWNERS);
    let landing = begin_landing(&mut world, OWNER_WAY, None);
    assert_path(&world, &landing, Some("one of you"));
    assert_waiting(&mut world, &landing, DEFAULT_SIGN_OFFS, false);
    approval_identity::post_approval_read(&mut world, landing.task, FIRST_OWNER);
    assert_landed(&mut world, &landing, DEFAULT_SIGN_OFFS);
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

#[test]
fn one_landing_milestone_lands_its_branch_whole() {
    const TITLE: &[u8] = b"Ship the examples together";
    const FIRST_EXAMPLE: &[u8] = b"examples/first.md";
    const FIRST_GOAL: u8 = 110;
    const DELEGATE_FIRST_CHANGE: u64 = 113;
    const OTHER_CHANGE: u8 = 111;
    const CONCLUDE: u8 = 112;
    const NEWS: &[u8] = b"news.md";
    const NEWS_WORDS: &[u8] = b"News from another change.\n";
    // The goals and milestone require CI when they land, not changes into goals or catch-up.
    let mut world = gallery_world_with(
        &[ONE_LANDING, HAND_IT_OVER],
        OWNERS,
        &stock_defaults(),
        StoryLimits {
            merge_kind: true,
            goal_files: HELD_WITHOUT_CI,
            forge_commits: Some(20), // Home, two goals' edits and landings, unrelated work, catch-up and final merge.
            ..StoryLimits::default()
        },
    );
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, WORKER, 0, spend, Box::new([protocol::merge_bound()]));
    let person = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner sign-in"))
        .expect("owner");
    let mut request = ways::start_request(MILESTONE_BUDGET, TITLE);
    request.way = Some(ONE_LANDING.into());
    let milestone = start(&mut world, START_MILESTONE, request, ONE_LANDING);
    let branch = format!("temper/{milestone}/g{milestone}");
    let branch = branch.as_bytes();
    let main_before = branch_tip(&mut world, MAIN);

    let goals = [(FIRST_GOAL, DELEGATE_FIRST_CHANGE, FIRST_EXAMPLE), (ADD_GOAL, DELEGATE_CHANGE, EXAMPLE)]
        .map(|(key, call, file)| land_nested_goal(&mut world, milestone, branch, key, call, file));
    assert_eq!(branch_tip(&mut world, MAIN), main_before, "both goals land only into the milestone");

    let mut request = ways::start_request(GOAL_BUDGET, b"Post unrelated news");
    request.way = Some(HAND_IT_OVER.into());
    let other = start(&mut world, OTHER_CHANGE, request, HAND_IT_OVER);
    let producer = reviews::producer_for(&mut world, other);
    let at = world.assigned.len();
    ways::produce(&mut world, other, &producer, &[(NEWS, NEWS_WORDS)], raw::Check::Passed);
    review_stock_change_landing(&mut world, other, at);
    assert_taken(&world, other, person, &[other]);
    let main = branch_tip(&mut world, MAIN);
    assert_ne!(main, main_before, "the unrelated change landed in main");
    let catch_up = catch_up_milestone(&mut world, milestone, branch, main);
    let caught_up = branch_tip(&mut world, branch);
    assert_file(&mut world, caught_up, NEWS, NEWS_WORDS);
    let path = world.work_path(milestone, person, None).expect("the milestone's path while live");
    assert_eq!(
        path.stops.iter().filter(|stop| stop.step == Step::CatchUp).map(|stop| stop.needed).collect::<Vec<_>>(),
        [true, false],
        "the goal catches up when needed; the milestone catches up after each landing",
    );

    let at = world.assigned.len();
    assert!(matches!(
        milestones::ask(
            &mut world,
            CONCLUDE,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Conclude { task: milestone }
            )
        ),
        people::Outcome::Concluded { .. }
    ));
    let closer = wait_for_closer(&mut world, milestone);
    let landing = goal_closer::wait_landing(&mut world, closer);
    let row = change_row(&world, landing);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (branch, MAIN));
    let head = branch_tip(&mut world, branch);
    status(&mut world, head, raw::Check::Passed);
    approve_review(&mut world, landing, at);
    // The owner admits the change to the queue. A clean update carries that approval.
    assert_approval_wait(&mut world, landing, main, DEFAULT_SIGN_OFFS, None);
    approval_identity::post_approval_read(&mut world, landing, FIRST_OWNER);
    check_after_clean_update(&mut world, landing, branch, head, main);
    ways::landed(&mut world, landing);
    goal_closer::wait_ended(&mut world, milestone);
    assert_eq!(change_row(&world, landing).signed.len(), 1);

    for (change, goal_landing) in goals {
        assert_path_taken(&world, milestone, &path, &[change, goal_landing, catch_up, landing]);
    }
    let main = branch_tip(&mut world, MAIN);
    for (path, words) in [(FIRST_EXAMPLE, CONTENT), (EXAMPLE, CONTENT), (NEWS, NEWS_WORDS)] {
        assert_file(&mut world, main, path, words);
    }
    let row = milestones::stored(&world, milestone);
    assert_eq!(row.ended.as_ref().expect("milestone end").outcome, forge_top::MilestoneOutcome::Complete);
    let totals = milestone_branch::totals(&mut world, milestone);
    assert_eq!((totals.done, totals.failed, totals.closed, totals.live), (2, 0, 0, 0));
    let report = goal_closer::result_words(&world, milestone);
    assert_eq!(report, goal_closer::result_words(&world, closer));
    let title = std::str::from_utf8(TITLE).expect("milestone title");
    assert!(
        report.starts_with(
            format!("Milestone T{milestone}: {title}\nConcluded: 2 done, 0 failed, 0 cancelled.\n").as_bytes()
        ),
        "{}",
        String::from_utf8_lossy(report)
    );
    world.close();
}

fn check_after_clean_update(world: &mut World, landing: u64, branch: &[u8], head: u64, main: u64) {
    // The fake forge's queue merge brings in the catch-up's files, not its second parent.
    // The final queue update records that ancestry and CI must check the new head.
    until(world, LANDING_TICKS, "the clean queue update needs CI at its new head", |world| {
        world.fake.branch(REPO, branch).is_some_and(|tip| {
            tip != head && *change_state(world, landing) == (State::Checking { head: translate::commit(tip) })
        })
    });
    let updated = branch_tip(world, branch);
    assert_eq!(branch_tip(world, MAIN), main, "main still waits for CI on the updated head");
    status(world, updated, raw::Check::Passed);
}

fn land_nested_goal(world: &mut World, milestone: u64, branch: &[u8], key: u8, call: u64, file: &[u8]) -> (u64, u64) {
    let mut request = ways::start_request(GOAL_BUDGET, b"Polish one example");
    request.into = Some(milestone);
    let at = world.assigned.len();
    let goal = start(world, key, request, ONE_LANDING);
    let run = reviews::next_assignment(world, at);
    assert_eq!(run.task, goal);
    let goal_branch = format!("temper/{milestone}/g{goal}");
    let change = delegate_change(world, &run, goal_branch.as_bytes(), call);
    let producer = reviews::producer_for(world, change);
    ways::produce(world, change, &producer, &[(file, CONTENT)], None);
    ways::landed(world, change);

    let at = world.assigned.len();
    finish_run(
        world,
        &run,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"The example is ready.".as_slice().into() },
    );
    let closer = wait_for_closer(world, goal);
    let landing = goal_closer::wait_landing(world, closer);
    let row = change_row(world, landing);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (goal_branch.as_bytes(), branch));
    let tip = branch_tip(world, goal_branch.as_bytes());
    status(world, tip, raw::Check::Passed);
    review_landing(world, landing, at);
    goal_closer::wait_ended(world, goal);
    (change, landing)
}

fn catch_up_milestone(world: &mut World, milestone: u64, branch: &[u8], main: u64) -> u64 {
    let job = catch_up::next_job(world, milestone);
    let tasks::Party::Task(change) = live_task(world, job.run.raw()).requester else { panic!("catch-up change") };
    let row = live_task(world, change);
    assert_eq!(row.requester, tasks::Party::Task(milestone));
    let commit = translate::commit(main);
    let hex = forge_top::commit_text(&commit);
    let short = std::str::from_utf8(&hex[..12]).expect("short commit");
    assert_eq!(row.spec.words.as_ref(), format!("Catch milestone {milestone} up from main at {short}.").as_bytes());
    let row = change_row(world, change);
    assert_eq!(row.base.as_ref(), branch);
    assert_eq!(row.catch_up, Some(commit));
    let head = branch_tip(world, branch);
    // The edits are disjoint; preserve the held tree and the new file from main.
    let main_tree = &world.fake.object(main).expect("main's tip").tree;
    let held_tree = &world.fake.object(head).expect("milestone branch tip").tree;
    let tree: std::collections::BTreeMap<_, _> =
        main_tree.iter().chain(held_tree.iter()).map(|(path, content)| (path.clone(), content.clone())).collect();
    let files = tree.into_iter().map(|(path, content)| raw::File { path, content }).collect();
    push_merge_tree(world, Writer::Job(WORKER, &job), head, main, files);
    catch_up::finish_job(world, &job, b"{\"left\":[]}");
    ways::landed(world, change);
    goal_closer::wait_ended(world, change);
    change
}

fn approve_review(world: &mut World, landing: u64, at: usize) {
    let floor = ways::floor_words(world);
    let reviewer = ways::reviewer(world, landing, at, &floor);
    assert!(!matches!(change_row(world, landing).change.state, State::Landed { .. }), "waits for review");
    ways::approve(world, &reviewer);
}

fn review_landing(world: &mut World, landing: u64, at: usize) {
    approve_review(world, landing, at);
    ways::landed(world, landing);
}

fn review_stock_change_landing(world: &mut World, landing: u64, at: usize) {
    approve_review(world, landing, at);
    approve_stock_named_review(world, landing);
    ways::landed(world, landing);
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
