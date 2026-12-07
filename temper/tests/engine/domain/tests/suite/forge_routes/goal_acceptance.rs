//! The closer's acceptance of routed findings (temper/docs/design/domain/finding-acceptance.md, 5 and 7).
use super::{
    Until, World, change_claims, close_change, engine, finding_claim_landings, forge_top, forge_world, goal_branch,
    goal_closer, goal_closes, goal_delivery, goal_landing, live_task, raw, red_findings, tiers, translate,
};
use forge_top::{
    FindingKind, FindingState, Triage,
    settings::{AreaOwner, ProjectTriager, Value},
};
use jig_domain_tasks as tasks;
use temper_engine_domain_forge_closer::AcceptanceStands;
use temper_engine_domain_world::{starting::send_application, tier_runs};

const PROJECT: u32 = 1;
const FINDING: u32 = 1;
const LATE: u32 = 2;
const WORDS: &str = "the goal's routed findings are neither claimed nor returned: finding 1/1. Claim each with a change that names it, and its test where its proof needs one, or return it with why.";
const CLAIM: &[u8] = b"Fix checkout\n\nFixes-finding: 1\nFinding-test: 1 suite.findings::claimed";
const CLOSE_DONE: &[u8] = br#"{"settled":[],"hook":"none"}"#;
const WHY: &[u8] = b"This belongs with its owner";

fn landing_tier() -> tier_runs::Tier {
    tier_runs::Tier { wait: temper_engine_domain_forge_change::Wait::Landed, ..tier_runs::Tier::default() }
}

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
    let (world, goal, branch) = unclaimed_goal(true);
    let (mut world, goal, branch, closer) = hold_after_close(world, goal, branch);
    assert_held(&mut world, goal.task, closer);
    (world, goal, branch, closer)
}

fn hold_after_close(
    mut world: World,
    goal: engine::Assignment,
    branch: Box<[u8]>,
) -> (World, engine::Assignment, Box<[u8]>, u64) {
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    let job = goal_closer::close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("the close change") };
    close_change::finish_with(&mut world, &job, CLOSE_DONE);
    goal_closer::wait_ended(&mut world, close);
    goal_closer::wait_held(&mut world, closer, goal.task);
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
    goal_closer::wait_ended(&mut world, closer);
    world.drain_cut();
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
    // Restore a route changed outside a deciding write so only measurement rechecks it.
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

const WAIT_STEPS: u32 = 1000; // A held-branch landing's world bound, including its forge reads.

fn checked_findings_goal() -> (World, engine::Assignment, Box<[u8]>) {
    let (mut world, goal, branch) = goal_closer::goal_world_with_checked_findings();
    file(&mut world, 105, FINDING);
    route(&mut world, 106, FINDING, goal.task);
    (world, goal, branch)
}

fn checking_claim() -> (World, engine::Assignment, Box<[u8]>, u64, u64, u64, u64) {
    let (mut world, goal, branch) = checked_findings_goal();
    let (claim, _) = finding_claim_landings::land_goal_change(&mut world, &goal, &branch, 93, CLAIM);
    let head = goal_branch::branch_tip(&mut world, &branch);
    goal_landing::status(&mut world, head, raw::Check::Pending);
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    let landing = goal_closer::wait_landing(&mut world, closer);
    goal_landing::wait_checking(&mut world, landing, head);
    let goal = goal_closer::wake_goal(&mut world, goal.task, 104);
    (world, goal, branch, closer, landing, head, claim)
}

fn acceptance(world: &World, closer: u64) -> &temper_engine_domain_forge_closer::Acceptance {
    &goal_closer::closer_row(world, closer).expect("closer row").closer.acceptance
}

fn waiting_for_acceptance(world: &World, landing: u64, head: u64) -> bool {
    use jig_domain_core::{WaitObject, test_access};
    use temper_client_protocol_wire::waits;
    let head = forge_top::commit_text(&translate::commit(head));
    let expected = [&b"its goal's acceptance at "[..], &head[..12]].concat();
    let records = test_access::core(world.root.test_engine()).waits(landing);
    records.own.iter().any(|wait| {
        let WaitObject::Procedure { things, .. } = &wait.object else { return false };
        things.iter().any(|thing| {
            let Some(name) = waits::thing_name(thing.what) else { return false };
            let Some(prefix) = waits::thing_head(thing.what, thing.number) else { return false };
            [name, b" ", &prefix].concat() == expected
        })
    })
}

#[test]
fn design_delivery_rechecks_the_fenced_findings_at_its_head() {
    let (mut world, goal, _, closer, landing, old, _) = checking_claim();
    assert_eq!(acceptance(&world, closer).head, Some(translate::commit(old)));
    let head = goal_delivery::deliver(&mut world, &goal, old, b"design.md");
    goal_landing::status(&mut world, head, raw::Check::Passed);
    let new = translate::commit(head);
    let pull = goal_landing::row(&world, landing).pull.expect("live landing pull");
    for _ in 0..WAIT_STEPS {
        world.tick();
        if acceptance(&world, closer).head == Some(new) {
            break;
        }
        assert!(
            !world.writes.iter().any(|write| matches!(write,
            skein_forge::api::Write::Merge { number, .. } if *number == pull)),
            "no merge before acceptance"
        );
    }
    let accepted = acceptance(&world, closer);
    assert_eq!((accepted.stands, accepted.head), (AcceptanceStands::Passed, Some(translate::commit(head))));
    assert_eq!(accepted.set.as_ref(), [FINDING]);
    goal_landing::assert_landing_at(&mut world, landing, head);
    goal_landing::finish_goal(&mut world, &goal);
    world.close();
}

fn revert_checkout(world: &mut World, goal: &engine::Assignment, branch: &[u8], claim: u64) -> u64 {
    let answer =
        super::change_tool::change_landing(world, goal, 111, None, b"Undo checkout", Some(engine::ChangeLanding::Goal));
    let engine::CallAnswer::Delegated(made) = answer else { panic!("revert delegated: {answer:?}") };
    let change = made[0].task;
    let producer = goal_closer::producer_for(world, change);
    let base = goal_branch::branch_tip(world, branch);
    let reverted = finding_claim_landings::merged(world, claim);
    let sha = forge_top::commit_text(&reverted);
    let message = [b"Undo checkout\n\nThis reverts commit ".as_slice(), &sha, b"."].concat();
    let files = world
        .fake
        .object(base)
        .expect("goal branch tip")
        .tree
        .iter()
        .filter(|(path, _)| path.as_ref() != b"checkout")
        .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
        .collect();
    let head = super::fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(base), None, files, &message)
        .expect("the revert fits");
    // The engine world's worker supplies the parsed trailers at checked push admission.
    change_claims::push_revert(world, &producer, head, reverted);
    goal_landing::finish_goal_change(world, change, &producer);
    goal_branch::branch_tip(world, branch)
}

#[test]
fn reverting_new_work_holds_the_landing_until_release() {
    let (mut world, goal, branch, closer, landing, _, claim) = checking_claim();
    let head = revert_checkout(&mut world, &goal, &branch, claim);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_closer::wait_held(&mut world, closer, goal.task);
    goal_closer::assert_hold_words(&world, closer, WORDS);
    let kept = acceptance(&world, closer);
    assert_eq!((kept.stands, kept.head), (AcceptanceStands::Held, Some(translate::commit(head))));
    assert_eq!(kept.left.as_ref(), [FINDING]);
    assert!(finding_claim_landings::finding(&world, FINDING).claim.is_none());
    let pull = goal_landing::row(&world, landing).pull.expect("live landing pull");
    assert!(!world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::Merge { number, .. } if *number == pull)));
    assert!(waiting_for_acceptance(&world, landing, head));
    world.signed_in = None;
    world.sign_in();
    let revision = live_task(&world, closer).revisions.hold;
    let released = super::milestones::ask(
        &mut world,
        110,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Release { task: closer, revision, again: None },
        ),
    );
    assert!(matches!(released, jig_domain_people::Outcome::Released { .. }), "{released:?}");
    let returned = finding_claim_landings::finding(&world, FINDING);
    assert_eq!((returned.state, returned.goal), (FindingState::New, None));
    assert_eq!(returned.why.as_deref(), Some(format!("goal {} landed without it", goal.task).as_bytes()));
    goal_landing::assert_landing_at(&mut world, landing, head);
    world.oracle_settle();
}

#[test]
fn late_routes_stay_out_of_a_live_landings_recheck() {
    let (mut world, goal, _, closer, landing, old, _) = checking_claim();
    file(&mut world, 112, LATE);
    route(&mut world, 113, LATE, goal.task);
    let head = goal_delivery::deliver(&mut world, &goal, old, b"late-design.md");
    goal_landing::assert_landing_at(&mut world, landing, head);
    assert_eq!(acceptance(&world, closer).set.as_ref(), [FINDING]);
    goal_landing::finish_goal(&mut world, &goal);
    let late = finding_claim_landings::finding(&world, LATE);
    assert_eq!((late.state, late.goal), (FindingState::New, None));
    assert_eq!(late.why.as_deref(), Some(format!("routed after goal {}'s landing", goal.task).as_bytes()));
    world.close();
}

#[test]
fn a_released_check_does_not_pin_the_landing_head() {
    let (mut world, goal, branch) = checked_findings_goal();
    let old = goal_landing::land_into_goal(&mut world, &goal, &branch, 93, b"implementation");
    goal_landing::status(&mut world, old, raw::Check::Pending);
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    assert_held(&mut world, goal.task, closer);
    release(&mut world, &goal, closer);
    let landing = goal_closer::wait_landing(&mut world, closer);
    goal_landing::wait_checking(&mut world, landing, old);
    let goal = goal_closer::controlling_goal(&mut world, &goal);
    let head = goal_delivery::deliver(&mut world, &goal, old, b"released-design.md");
    goal_landing::assert_landing_at(&mut world, landing, head);
    assert_eq!(
        (acceptance(&world, closer).stands, acceptance(&world, closer).head),
        (AcceptanceStands::Released, Some(translate::commit(old)))
    );
    goal_landing::finish_goal(&mut world, &goal);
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

fn releases(world: &World, closer: u64) -> Vec<tasks::Party> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| {
            if let engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(history))) = record
                && history.task == closer
                && history.change == tasks::Change::Released
            {
                Some(history.by)
            } else {
                None
            }
        })
        .collect()
}

fn assert_deployment_release(world: &World, closer: u64) {
    assert_eq!(releases(world, closer), [tasks::Party::Deployment { project: PROJECT }]);
    let acceptance = &goal_closer::closer_row(world, closer).expect("closer row").closer.acceptance;
    assert_eq!(acceptance.stands, AcceptanceStands::Passed);
    assert!(acceptance.left.is_empty());
}

fn finish_landing(world: &mut World, closer: u64, branch: &[u8]) -> u64 {
    let landing = goal_closer::wait_landing(world, closer);
    let head = world.fake.branch(b"org/repo", branch).expect("goal branch tip");
    goal_landing::status(world, head, raw::Check::Passed);
    goal_closer::wait_ended(world, closer);
    assert!(matches!(
        goal_landing::row(world, landing).change.state,
        temper_engine_domain_forge_change::State::Landed { .. }
            | temper_engine_domain_forge_change::State::Cleared { .. }
    ));
    landing
}

fn return_tool(number: u32) -> engine::Tool {
    engine::Tool::Finding(engine::FindingCall::Return { number, why: WHY.into() })
}

fn assert_returned(answer: &engine::CallAnswer) {
    assert!(
        matches!(answer, engine::CallAnswer::Finding(answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge_top::FindingReply { result: Ok(forge_top::FindingDone::Returned(_)), .. }))),
        "return refused: {answer:?}"
    );
}

fn return_finding(world: &mut World, goal: &engine::Assignment, number: u32) {
    let run = goal_closer::controlling_goal(world, goal);
    assert_returned(&world.scripted_call(&run, 110, return_tool(number)));
}

#[test]
fn a_landed_claim_releases_and_reopens_close_for_the_new_work() {
    let (mut world, goal, branch) = goal_closer::goal_world_with_finding_tier(true, Some(landing_tier()));
    tiers::baseline(&mut world);
    file(&mut world, 105, FINDING);
    route(&mut world, 106, FINDING, goal.task);
    let (mut world, goal, branch, closer) = hold_after_close(world, goal, branch);
    let before = goal_closer::closer_row(&world, closer).unwrap().closer.acceptance.clone();
    let run = goal_closer::controlling_goal(&mut world, &goal);
    let (change, producer) = goal_landing::start_goal_child(&mut world, &run, &branch, 111, CLAIM, b"checkout", b"");
    goal_landing::report_produced_change(&mut world, &producer);
    tier_runs::until(&mut world, 1000, "claim recorded", |world| {
        finding_claim_landings::finding(world, FINDING).claim.is_some()
    });
    assert_deployment_release(&world, closer);
    let passed = &goal_closer::closer_row(&world, closer).unwrap().closer.acceptance;
    assert_eq!((&passed.set, passed.head), (&before.set, before.head));
    goal_closer::wait_ended(&mut world, change);
    let run = goal_closer::controlling_goal(&mut world, &goal);
    goal_closes::park_goal(&mut world, &run);
    let job = goal_closer::close_job(&mut world);
    let row = goal_closer::closer_row(&world, closer).unwrap();
    assert_eq!(row.close_changes.len(), 2);
    assert_eq!(live_task(&world, job.run.raw()).requester, tasks::Party::Task(row.close_changes[1]));
    close_change::finish_with(&mut world, &job, CLOSE_DONE);
    let landing = finish_landing(&mut world, closer, &branch);
    let finding = finding_claim_landings::finding(&world, FINDING);
    assert_eq!(finding.state, FindingState::Claimed);
    let claim = finding.claim.as_ref().expect("claim carried to main");
    assert_eq!((claim.change, claim.branch.as_ref()), (change, b"main".as_slice()));
    assert_eq!(claim.integrated.as_ref().unwrap().commit, finding_claim_landings::merged(&world, landing));
    tier_runs::until(&mut world, 2000, "landing tier settled", |world| {
        let row = tier_runs::tier(world);
        row.record.sequence == 2 && row.posting.is_none()
    });
    world.close();
}

#[test]
fn returning_the_last_finding_releases_without_moving_the_branch() {
    let (mut world, goal, branch, closer) = held_goal();
    let (owner, _) = goal_closer::start_goal_in(&mut world, 108, true, b"Own findings");
    red_findings::save_finding_settings(
        &mut world,
        PROJECT,
        15,
        &Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(owner.task) }),
        109,
    );
    let head = world.fake.branch(b"org/repo", &branch);
    let base = world.fake.branch(b"org/repo", b"main");
    let run = goal_closer::controlling_goal(&mut world, &goal);
    world.scripted_read_inbox(&run);
    let answers = world.answers.len();
    let turn = live_task(&world, goal.task).turn() + 1;
    let event = world.protocol.call(
        skein_lib::Token::new(7),
        goal.task,
        run.attempt,
        110,
        engine::Call { completion: turn, position: 1, tool: return_tool(FINDING) },
    );
    world.send(event);
    let (_, writes) = world.store.pending.iter().find(|(_, writes)| writes.iter().any(|write| {
        matches!(write, engine::Write::Save(engine::Record::Forge { row })
            if matches!(row.as_ref(), forge_top::Stored::Finding(row) if row.number == FINDING && row.why.as_deref() == Some(WHY)))
    })).expect("the return's decision awaits commit");
    assert!(writes.iter().any(|write| matches!(write,
        engine::Write::Save(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(history))))
            if history.task == closer && history.change == tasks::Change::Released && history.by == (tasks::Party::Deployment { project: PROJECT })
    )), "the return keeps the deployment release in its decision");
    assert!(
        writes.iter().any(|write| matches!(write,
            engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge_top::Stored::Closer(row)
                if row.task == closer && row.closer.acceptance.stands == AcceptanceStands::Passed)
        )),
        "the return keeps the passed check in its decision"
    );
    assert_eq!(world.fake.branch(b"org/repo", &branch), head);
    assert_eq!(world.fake.branch(b"org/repo", b"main"), base);
    world.until(Until::Ready);
    assert_returned(&world.answers[answers]);
    assert_deployment_release(&world, closer);
    finish_landing(&mut world, closer, &branch);
    let row = finding_claim_landings::finding(&world, FINDING);
    assert_eq!((row.state, row.goal, row.why.as_deref()), (FindingState::New, None, Some(WHY)));
    assert_eq!(row.holding.as_ref().expect("owner holds the returned finding").holder, Some(owner.task));
    assert_eq!(row.hander, Some(forge_top::Filer::Task(goal.task)));
    world.close();
}

#[test]
fn only_the_last_departure_releases_a_closer_held_on_two_findings() {
    let (mut world, goal, branch) = unclaimed_goal(true);
    file(&mut world, 107, LATE);
    route(&mut world, 108, LATE, goal.task);
    let (mut world, goal, branch, closer) = hold_after_close(world, goal, branch);
    let revision = live_task(&world, closer).revisions.hold;
    let kept = goal_closer::closer_row(&world, closer).unwrap().closer.acceptance.clone();
    assert_eq!(kept.left.as_ref(), [FINDING, LATE]);
    return_finding(&mut world, &goal, FINDING);
    assert_eq!(releases(&world, closer), [] as [tasks::Party; 0]);
    assert_eq!(live_task(&world, closer).revisions.hold, revision);
    assert_eq!(goal_closer::closer_row(&world, closer).unwrap().closer.acceptance, kept);
    let (other, _) = goal_closer::start_goal_in(&mut world, 109, true, b"Fix it elsewhere");
    route(&mut world, 111, LATE, other.task);
    assert_deployment_release(&world, closer);
    finish_landing(&mut world, closer, &branch);
    world.close();
}

#[test]
fn a_clear_run_releases_the_closer_held_on_a_red() {
    let (mut world, goal, branch) = goal_closer::goal_world_with_finding_tier(false, Some(landing_tier()));
    file(&mut world, 105, FINDING);
    route(&mut world, 106, FINDING, goal.task);
    let mut red = finding_claim_landings::finding(&world, FINDING).clone();
    red.kind = FindingKind::Red;
    red.blame = Some(forge_top::FindingBlame {
        moved: None,
        strength: forge_top::BlameStrength::Unblamed,
        landings: Box::new([]),
    });
    red.signature = Some(forge_top::findings::FindingSignature {
        repository: forge_world::REPO,
        source: b"slow".as_slice().into(),
        ids: Box::new([b"suite.alpha".as_slice().into()]),
        first: Box::new([]),
        many: false,
    });
    world.drain_cut();
    world.store.seed(Box::new([change_claims::finding_record(red)]), Box::new([]));
    world.restart_same();
    let goal = goal_closer::controlling_goal(&mut world, &goal);
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    assert_held(&mut world, goal.task, closer);
    assert!(finding_claim_landings::finding(&world, FINDING).uncleared_red());

    // The pending baseline's enumerated pass clears the seeded red without a branch write.
    let head = goal_branch::branch_tip(&mut world, &branch);
    tier_runs::until(&mut world, 2000, "red cleared by the tier", |world| {
        finding_claim_landings::finding(world, FINDING).cleared.is_some()
    });
    assert_deployment_release(&world, closer);
    let row = finding_claim_landings::finding(&world, FINDING);
    assert_eq!((row.state, row.goal, row.cleared.unwrap().run), (FindingState::Routed, Some(goal.task), 1));
    assert_eq!(goal_branch::branch_tip(&mut world, &branch), head);
    finish_landing(&mut world, closer, &branch);
    tier_runs::until(&mut world, 2000, "landing tier settled", |world| {
        let row = tier_runs::tier(world);
        row.record.sequence == 2 && row.posting.is_none()
    });
    world.close();
}

#[test]
fn a_finding_write_does_not_release_a_held_closing_step() {
    let (mut world, goal, branch) = unclaimed_goal(true);
    goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    world.pace_forge_resume_on_tick();
    let closer = goal_closer::make_closer(&mut world, &goal, 94);
    let close = goal_closer::refuse_close(&mut world);
    goal_closer::wait_held(&mut world, close, goal.task);
    let run = goal_closer::controlling_goal(&mut world, &goal);
    let answer = world.scripted_call(
        &run,
        108,
        engine::Tool::Cancel { target: close, reason: b"close interrupted".as_slice().into() },
    );
    assert!(matches!(answer, engine::CallAnswer::Controlled), "{answer:?}");
    goal_closer::wait_ended(&mut world, close);
    goal_closer::wait_held(&mut world, closer, goal.task);
    let mut row = goal_closer::closer_row(&world, closer).unwrap().clone();
    let hold = row.closer.hold.clone();
    assert_eq!(
        hold,
        Some(temper_engine_domain_forge_closer::Hold::ClosingStep {
            step: temper_engine_domain_forge_closer::Step::Close,
            change: close
        })
    );
    // Even a retained acceptance marker cannot release a hold from a different cause.
    row.closer.acceptance.stands = AcceptanceStands::Held;
    row.closer.acceptance.set = Box::new([FINDING]);
    row.closer.acceptance.left = Box::new([FINDING]);
    world.store.seed(Box::new([engine::Record::Forge { row: Box::new(forge_top::Stored::Closer(row)) }]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    let revision = live_task(&world, closer).revisions.hold;
    return_finding(&mut world, &goal, FINDING);
    assert_eq!(releases(&world, closer), [] as [tasks::Party; 0]);
    assert_eq!(live_task(&world, closer).revisions.hold, revision);
    assert!(matches!(live_task(&world, closer).phase, tasks::Phase::Held { .. }));
    assert_eq!(goal_closer::closer_row(&world, closer).unwrap().closer.hold, hold);
    world.close();
}
