//! The closer's acceptance of routed findings (temper/docs/design/domain/finding-acceptance.md, 5 and 7).
use super::{
    Until, World, change_claims, close_change, engine, finding_claim_landings, forge_top, goal_branch, goal_closer,
    goal_closes, goal_landing, live_task, raw, red_findings, translate,
};
use forge_top::{
    FindingKind, FindingState, Triage,
    settings::{AreaOwner, ProjectTriager, Value},
};
use jig_domain_tasks as tasks;
use temper_engine_domain_forge_closer::AcceptanceStands;
use temper_engine_domain_world::starting::send_application;

const PROJECT: u32 = 1;
const FINDING: u32 = 1;
const LATE: u32 = 2;
const WORDS: &str = "the goal's routed findings are neither claimed nor returned: finding 1/1. Claim each with a change that names it, and its test where its proof needs one, or return it with why.";
const CLAIM: &[u8] = b"Fix checkout\n\nFixes-finding: 1\nFinding-test: 1 suite.findings::claimed";
const CLOSE_DONE: &[u8] = br#"{"settled":[],"hook":"none"}"#;

fn file(world: &mut World, key: u8, number: u32) {
    let mut filing = crate::findings::file(None);
    filing.title = format!("Finding {number} to fix").into_bytes().into_boxed_slice();
    send_application(world, key, u64::from(key), engine::Application::FileFinding(filing));
    world.until(Until::Ready);
    assert_eq!(finding_claim_landings::finding(world, number).kind, FindingKind::Qa);
}

fn route(world: &mut World, key: u8, number: u32, goal: u64) {
    send_application(
        world,
        key,
        u64::from(key),
        engine::Application::TriageFinding(forge_top::TriageFinding {
            project: PROJECT,
            number,
            act: Triage::Route(goal),
        }),
    );
    world.until(Until::Ready);
    assert_eq!(world.finding_triages.last(), Some(&forge_top::TriageFindingAnswer::Triaged));
    let row = finding_claim_landings::finding(world, number);
    assert_eq!((row.state, row.goal), (FindingState::Routed, Some(goal)));
}

fn assert_held(world: &mut World, goal: u64, closer: u64) {
    goal_closer::wait_held(world, closer, goal);
    goal_closer::assert_hold_words(world, closer, WORDS);
    let row = goal_closer::closer_row(world, closer).expect("closer row");
    assert!(row.landing_changes.is_empty());
    assert_eq!(row.closer.acceptance.stands, AcceptanceStands::Held);
    assert_eq!(row.closer.acceptance.left.as_ref(), [FINDING]);
}

fn unclaimed_goal(close: bool) -> (World, engine::Assignment, Box<[u8]>) {
    let (mut world, goal, branch) = goal_closer::goal_world_with_findings(close);
    file(&mut world, 105, FINDING);
    route(&mut world, 106, FINDING, goal.task);
    (world, goal, branch)
}

fn held_goal() -> (World, engine::Assignment, Box<[u8]>, u64) {
    let (mut world, goal, branch) = unclaimed_goal(true);
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    let job = goal_closer::close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("the close change") };
    close_change::finish_with(&mut world, &job, CLOSE_DONE);
    goal_closer::wait_ended(&mut world, close);
    assert_held(&mut world, goal.task, closer);
    (world, goal, branch, closer)
}

#[test]
fn an_unclaimed_finding_holds_after_close_before_landing() {
    let (mut world, _, _, _) = held_goal();
    world.close();
}

#[test]
fn an_unclaimed_finding_holds_when_close_is_skipped() {
    let (mut world, goal, branch) = unclaimed_goal(false);
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    assert_held(&mut world, goal.task, closer);
    assert!(goal_closer::closer_row(&world, closer).expect("closer row").close_changes.is_empty());
    world.close();
}

#[test]
fn a_claim_on_the_goal_branch_accepts_the_containment_head() {
    let (mut world, goal, branch) = finding_claim_landings::routed_qa_goal(FINDING);
    finding_claim_landings::land_goal_change(&mut world, &goal, &branch, 93, CLAIM);
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    let job = goal_closer::close_job(&mut world);
    close_change::finish_with(&mut world, &job, CLOSE_DONE);
    goal_closer::wait_landing(&mut world, closer);
    let head = translate::commit(goal_branch::branch_tip(&mut world, &branch));
    let acceptance = &goal_closer::closer_row(&world, closer).expect("closer row").closer.acceptance;
    assert_eq!((acceptance.stands, acceptance.head), (AcceptanceStands::Passed, Some(head)));
    assert_eq!(acceptance.set.as_ref(), [FINDING]);
    assert!(acceptance.left.is_empty());
    assert_eq!(live_task(&world, closer).revisions.hold, 0);
    world.oracle_settle();
}

#[test]
fn a_cleared_routed_red_needs_no_claim() {
    let (mut world, goal, branch) = unclaimed_goal(false);
    let mut red = finding_claim_landings::finding(&world, FINDING).clone();
    red.kind = FindingKind::Red;
    red.blame = Some(forge_top::FindingBlame {
        moved: None,
        strength: forge_top::BlameStrength::Owned,
        landings: Box::new([]),
    });
    red.cleared = Some(forge_top::FindingCleared { run: 1, at: red.at });
    world.store.seed(Box::new([change_claims::finding_record(red)]), Box::new([]));
    world.restart_same();
    let goal = goal_closer::controlling_goal(&mut world, &goal);
    assert!(finding_claim_landings::finding(&world, FINDING).claim.is_none());
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    goal_closer::wait_ended(&mut world, closer);
    let row = goal_closer::closer_row(&world, closer).expect("closer row");
    assert_eq!(row.landing_changes.len(), 1);
    assert_eq!(row.closer.acceptance.stands, AcceptanceStands::Passed);
    assert_eq!(row.closer.acceptance.set.as_ref(), [FINDING]);
    assert_ne!(goal_closer::result_words(&world, closer), b"");
    assert_eq!(goal_landing::ended(&world, closer).expect("closed").revisions.hold, 0);
    world.close();
}

fn release(world: &mut World, goal: &engine::Assignment, closer: u64) {
    let run = goal_closer::controlling_goal(world, goal);
    let revision = live_task(world, closer).revisions.hold;
    let answer = world.scripted_call(&run, 110, engine::Tool::Release { target: closer, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    world.until(Until::Ready);
}

#[test]
fn releasing_acceptance_returns_only_what_the_hold_left() {
    let (mut world, goal, branch, closer) = held_goal();
    let (owner, _) = goal_closer::start_goal_in(&mut world, 108, true, b"Own findings");
    red_findings::save_finding_settings(
        &mut world,
        PROJECT,
        15,
        &Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(owner.task) }),
        109,
    );
    let run = goal_closer::controlling_goal(&mut world, &goal);
    let (work, producer) = goal_landing::start_goal_child(&mut world, &run, &branch, 111, b"New work", b"other", b"");
    release(&mut world, &run, closer);
    let returned = finding_claim_landings::finding(&world, FINDING);
    assert_eq!((returned.state, returned.goal, returned.hander), (FindingState::New, None, None));
    assert_eq!(returned.why.as_deref(), Some(format!("goal {} landed without it", goal.task).as_bytes()));
    let holding = returned.holding.as_ref().expect("a holding at the owner");
    assert_eq!(holding.holder, Some(owner.task));
    let row = goal_closer::closer_row(&world, closer).expect("released closer");
    assert_eq!(row.closer.acceptance.stands, AcceptanceStands::Released);
    assert!(row.landing_changes.is_empty(), "the goal is still working");
    file(&mut world, 112, LATE);
    route(&mut world, 113, LATE, goal.task);
    goal_landing::finish_goal_change(&mut world, work, &producer);
    let run = goal_closer::controlling_goal(&mut world, &goal);
    goal_closes::park_goal(&mut world, &run);
    let job = goal_closer::close_job(&mut world);
    close_change::finish_with(&mut world, &job, CLOSE_DONE);
    goal_closer::wait_landing(&mut world, closer);
    let row = goal_closer::closer_row(&world, closer).expect("closer row");
    assert_eq!(row.closer.acceptance.stands, AcceptanceStands::Released);
    assert_eq!(row.closer.acceptance.set.as_ref(), [FINDING]);
    assert_eq!(finding_claim_landings::finding(&world, LATE).goal, Some(goal.task));
    world.oracle_settle();
}

#[test]
fn measurement_checks_again_at_the_current_routing() {
    let (mut world, goal, branch, closer) = held_goal();
    let revision = measure(&mut world, &goal, closer, 110);
    assert_held(&mut world, goal.task, closer);
    assert!(live_task(&world, closer).revisions.hold > revision);
    let (other, _) = goal_closer::start_goal_in(&mut world, 108, true, b"Fix it elsewhere");
    // This base's triage refuses a second route of a routed finding. Restore a
    // finding whose route changed while the acceptance hold was already kept.
    let mut redirected = finding_claim_landings::finding(&world, FINDING).clone();
    redirected.goal = Some(other.task);
    world.store.seed(Box::new([change_claims::finding_record(redirected)]), Box::new([]));
    world.restart_same();
    measure(&mut world, &goal, closer, 111);
    goal_closer::wait_landing(&mut world, closer);
    let acceptance = &goal_closer::closer_row(&world, closer).expect("closer row").closer.acceptance;
    assert_eq!(acceptance.stands, AcceptanceStands::Passed);
    assert!(acceptance.set.is_empty());
    let head = goal_branch::branch_tip(&mut world, &branch);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    world.close();
}

fn measure(world: &mut World, goal: &engine::Assignment, closer: u64, call: u64) -> u64 {
    let run = goal_closer::controlling_goal(world, goal);
    let revision = live_task(world, closer).revisions.hold;
    let answer = world.scripted_call(&run, call, engine::Tool::Measure { target: closer, revision });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
    world.until(Until::Ready);
    revision
}

#[test]
fn an_unclaimed_finding_holds_before_a_contained_goal_reports() {
    let (mut world, goal, branch) = unclaimed_goal(false);
    let base = goal_branch::branch_tip(&mut world, b"main");
    assert_eq!(goal_branch::branch_tip(&mut world, &branch), base);
    goal_closes::park_goal(&mut world, &goal);
    if let Some(run) = red_findings::reminded_run(&mut world, &goal) {
        goal_closes::park_goal(&mut world, &run);
    }
    let closer = goal_closes::closer_of(&mut world, goal.task);
    assert_held(&mut world, goal.task, closer);
    let acceptance = &goal_closer::closer_row(&world, closer).expect("closer row").closer.acceptance;
    assert_eq!(acceptance.head, Some(translate::commit(base)));
    world.close();
}
