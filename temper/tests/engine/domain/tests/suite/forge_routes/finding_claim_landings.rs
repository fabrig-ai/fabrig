//! Claims follow enclosing landings (temper/docs/design/domain/finding-proofs.md, 5–8).
use super::{
    Until, World, cancel_task, change_claims, engine, forge_top, forge_world, goal_closes, goal_landing, goal_tier,
    translate,
};
use forge_top::{ClaimIntegration, ClaimTest, Finding, FindingClaim, FindingKind, FindingState};
use jig_domain_tasks as tasks;
use skein_forge::api::Commit;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_world::{starting, tier_runs};

pub(super) const NUMBER: u32 = 4;
pub(super) const MAIN: &[u8] = b"main";
pub(super) const WORDS: &[u8] = b"Fix checkout\n\nFixes-finding: 4\nFinding-test: 4 suite.findings::claimed";
const PROJECT: u32 = 1;
const GOAL: u8 = 92;
const NEXT_GOAL: u8 = 103;
const ROUTE: u8 = 101;
const CHANGE: u64 = 94;
const REVERT: u64 = 95;
const REPLACEMENT: u64 = 96;
const SHOW: u64 = 102;
const FIRST_CLAIM: u32 = 1;
const SECOND_CLAIM: u32 = 2;
const WORKER_SLOTS: u32 = 3; // Two goals and a producer may be live.

pub(super) fn finding(world: &World, number: u32) -> &Finding {
    super::red_findings::findings(world).into_iter().find(|row| row.number == number).expect("durable finding")
}

fn first_goal() -> (World, engine::Assignment, Box<[u8]>) {
    routed_qa_goal(NUMBER)
}

pub(super) fn routed_qa_goal(number: u32) -> (World, engine::Assignment, Box<[u8]>) {
    let mut world = tier_runs::goal_world_with_slots(Some(WORKER_SLOTS));
    world.store.seed(Box::new([change_claims::finding(number, FindingKind::Qa)]), Box::new([]));
    goal_tier::adopt_and_offer(&mut world, WORKER_SLOTS);
    let (goal, branch) = start_goal(&mut world, GOAL);
    starting::send_application(
        &mut world,
        ROUTE,
        u64::from(ROUTE),
        engine::Application::TriageFinding(forge_top::TriageFinding {
            project: PROJECT,
            number,
            act: forge_top::Triage::Route(goal.task),
        }),
    );
    world.until(Until::Ready);
    (world, goal, branch)
}

fn start_goal(world: &mut World, request: u8) -> (engine::Assignment, Box<[u8]>) {
    let goal = tier_runs::goal(world, request);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    (goal, branch)
}

pub(super) fn land_goal_change(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    words: &[u8],
) -> (u64, Commit) {
    let (task, producer) = goal_landing::start_goal_child(world, goal, branch, call, words, b"checkout", b"");
    let source = producer.workspace.repositories[0].push.as_deref().expect("the change's own branch");
    let head = world.fake.branch(b"org/repo", source).expect("the producer pushed");
    goal_landing::finish_goal_change(world, task, &producer);
    (task, translate::commit(head))
}

pub(super) fn merged(world: &World, task: u64) -> Commit {
    match goal_landing::row(world, task).change.state {
        State::Landed { merge, .. } | State::Cleared { merge } => merge,
        state => panic!("expected a merge: {state:?}"),
    }
}

#[test]
fn a_claim_keeps_the_goal_change_and_its_test() {
    let (mut world, goal, branch) = first_goal();
    let (change, head) = land_goal_change(&mut world, &goal, &branch, CHANGE, WORDS);
    let row = finding(&world, NUMBER);
    assert_eq!((row.state, row.claims), (FindingState::Routed, FIRST_CLAIM));
    assert_eq!(
        row.claim,
        Some(FindingClaim {
            number: FIRST_CLAIM,
            change,
            pull: goal_landing::row(&world, change).pull,
            repository: forge_world::REPO,
            branch,
            commits: Box::new([head, merged(&world, change)]),
            test: Some(ClaimTest { repository: forge_world::REPO, id: change_claims::TEST.into() }),
            integrated: None,
            sources: Box::default(),
            missed: Box::default(),
        }),
    );
    world.oracle_settle();
}

#[test]
fn a_restored_goal_claim_integrates_when_its_closer_lands() {
    let (mut world, goal, branch) = first_goal();
    let (change, head) = land_goal_change(&mut world, &goal, &branch, CHANGE, WORDS);
    let merge = merged(&world, change);
    goal_closes::park_goal(&mut world, &goal);
    world.until(Until::ForgeReplies);
    world.restart_same();
    world.until(Until::Ready);
    let (_, closer_landing) = goal_closes::finish_closing(&mut world, goal.task, &branch);
    let integrated = merged(&world, closer_landing);
    let State::Landed { since, .. } = goal_landing::row(&world, closer_landing).change.state else {
        panic!("the fixture ends on the landing");
    };
    let row = finding(&world, NUMBER);
    let claim = row.claim.as_ref().expect("the integrated claim");
    assert_eq!(row.state, FindingState::Claimed);
    assert_eq!(claim.branch.as_ref(), MAIN);
    assert_eq!(claim.commits.as_ref(), [head, merge, integrated]);
    assert_eq!(claim.integrated, Some(ClaimIntegration { commit: integrated, at: since }));
    let holding = row.holding.as_ref().expect("the route kept a holding of no task");
    assert_eq!(
        (holding.holder, &holding.state, holding.due),
        (None, &forge_top::findings::HoldingState::Settled, None)
    );
    assert_eq!((row.ask.as_ref(), row.proved.as_ref()), (None, None));
    world.oracle_settle();
}

#[test]
fn finding_show_names_the_claim_and_its_test() {
    let (mut world, goal, branch) = first_goal();
    let (change, _) = land_goal_change(&mut world, &goal, &branch, CHANGE, WORDS);
    let pull = goal_landing::row(&world, change).pull.expect("a claiming pull");
    let name = engine::Tool::Finding(engine::FindingCall::Show { number: NUMBER });
    let answer = world.scripted_call(&goal, SHOW, name);
    let printed = temper_engine_smith::answer(&answer);
    let words = core::str::from_utf8(printed.text()).expect("finding readout");
    let claim = format!("claim: #1 by change {change}, pull request #{pull}\ntest: suite.findings::claimed");
    assert!(words.contains(&claim), "{words}");
    world.oracle_settle();
}

#[test]
fn the_first_goal_cannot_carry_a_replacement_claim() {
    let (mut world, first, branch) = first_goal();
    land_goal_change(&mut world, &first, &branch, CHANGE, WORDS);
    // Leave the closer's job pending while the other goal lands its claim.
    goal_closes::park_goal(&mut world, &first);
    let (other, other_branch) = start_goal(&mut world, NEXT_GOAL);
    let (replacement, head) = land_goal_change(&mut world, &other, &other_branch, REPLACEMENT, WORDS);
    let closer = goal_closes::closer_of(&mut world, first.task);
    let job = super::goal_closer::close_job(&mut world);
    super::close_change::finish_with(&mut world, &job, br#"{"settled":[],"hook":"none"}"#);
    let acceptance_held = |world: &World| matches!(tier_runs::task(world, closer).phase, tasks::Phase::Held { .. });
    tier_runs::until(
        &mut world,
        tier_runs::LANDING_TICKS,
        "the replacement claim cannot accept the first goal",
        acceptance_held,
    );
    let row = finding(&world, NUMBER);
    assert_eq!((row.state, row.goal), (FindingState::Routed, Some(first.task)));
    let revision = tier_runs::task(&world, closer).revisions.hold;
    let answer = super::milestones::ask(
        &mut world,
        110,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Release { task: closer, revision, again: None },
        ),
    );
    assert!(matches!(answer, jig_domain_people::Outcome::Released { .. }), "{answer:?}");
    super::goal_closer::wait_landing(&mut world, closer);
    let tip = super::goal_branch::branch_tip(&mut world, &branch);
    goal_landing::status(&mut world, tip, super::raw::Check::Passed);
    super::goal_closer::wait_ended(&mut world, closer);
    let row = finding(&world, NUMBER);
    assert_eq!((row.state, row.goal), (FindingState::New, None));
    let claim = row.claim.as_ref().expect("the replacement claim");
    assert_eq!((row.claims, claim.number, claim.change), (SECOND_CLAIM, SECOND_CLAIM, replacement));
    assert_eq!((claim.branch.as_ref(), claim.integrated), (other_branch.as_ref(), None));
    assert_eq!(claim.commits.as_ref(), [head, merged(&world, replacement)]);
    world.oracle_settle();
}

#[test]
fn a_cancelled_goal_returns_a_finding_with_its_claim() {
    let (mut world, goal, branch) = first_goal();
    land_goal_change(&mut world, &goal, &branch, CHANGE, WORDS);
    let claim = finding(&world, NUMBER).claim.clone().expect("a current claim on the goal branch");
    cancel_task(&mut world, goal.task);

    let why = format!("task {} was cancelled", goal.task);
    let row = finding(&world, NUMBER);
    assert_eq!(
        (row.state, row.goal, row.hander, row.why.as_deref()),
        (FindingState::New, None, None, Some(why.as_bytes()))
    );
    assert_eq!((row.claims, row.claim.as_ref()), (FIRST_CLAIM, Some(&claim)));
    world.oracle_settle();
}

#[test]
fn a_revert_before_integration_only_removes_the_claim() {
    let (mut world, goal, branch) = first_goal();
    let (fixed, _) = land_goal_change(&mut world, &goal, &branch, CHANGE, WORDS);
    let kept = finding(&world, NUMBER).holding.clone();
    let before = super::change_tool::change_landing(
        &mut world,
        &goal,
        REVERT,
        None,
        b"Revert the checkout",
        Some(engine::ChangeLanding::Goal),
    );
    let engine::CallAnswer::Delegated(made) = before else { panic!("revert delegated: {before:?}") };
    let change = made[0].task;
    let producer = super::goal_closer::producer_for(&mut world, change);
    let reverted = merged(&world, fixed);
    change_claims::land_revert(&mut world, change, &producer, &branch, reverted);
    let row = finding(&world, NUMBER);
    assert_eq!((row.state, row.claims, &row.claim, &row.holding), (FindingState::Routed, FIRST_CLAIM, &None, &kept));
    world.oracle_settle();
}
