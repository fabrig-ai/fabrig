//! A `JUnit` gate's run judges an integrated claim (temper/docs/design/domain/landing-proof.md, 2.2).
use super::{CHANGE, LANDING, PROJECT, REPO, World, api, change, clean_steps, landing, landings, raw, top};
use temper_engine_forge_world::translate;

const SEED: u64 = 31;
const OWNER: u64 = 1;
const PRODUCER: u64 = 2;
const FINDING: u32 = 4;
const CLAIM: u32 = 1;
const NEXT_CHANGE: u64 = 52;
const NEXT_LANDING: u64 = 62;
const SECOND_RUN: u64 = 2; // The claiming landing ran the first gate on its own candidate.
const MAIN: &[u8] = b"main";
const CLAIMING_BRANCH: &[u8] = b"temper/51";
const NEXT_BRANCH: &[u8] = b"temper/52";
const GATE: &[u8] = b"gate";
const TEST: &[u8] = b"checkout.opens";
const PASS: &[u8] = br#"<testsuite><testcase classname="checkout" name="opens"/></testsuite>"#;
const OTHER: &[u8] = br#"<testsuite><testcase classname="checkout" name="locks"/></testsuite>"#;
const FAILURE_PATH: &[u8] = b"failures";
const REPORT: &[u8] = b"report";
const ANSWER_SECONDS: u64 = 1; // One turn of replies and commits once the held artifact is released.

fn gate_world() -> World {
    let workflow = raw::Workflow {
        report: Some(raw::Report { artifact: REPORT.into(), format: raw::ReportFormat::Junit, deflate: false }),
        cue: Some(raw::Cue::Tests { path: FAILURE_PATH.into() }),
        ..super::super::landing_batches::workflow(false)
    };
    let mut world = landings::turn_in(World::batch_turn(SEED, Some(workflow)));
    assert!(world.project_landing(
        PROJECT,
        change::Way::Turn,
        Box::new([top::RepositoryGates {
            repository: REPO,
            tiers: Box::new([]),
            gates: Box::new([landing::Gate {
                name: GATE.into(),
                workflow: b"gate.yml".as_slice().into(),
                ignored: Box::new([b"docs".as_slice().into()]),
                blocking: true,
                base: false,
                report: Some(landing::GateReport {
                    artifact: REPORT.into(),
                    format: landing::Format::Junit,
                    fuzzy: None,
                    matched: None,
                    rest: None,
                }),
            }]),
        }])
    ));
    world
}

fn qa(world: &World) -> top::Finding {
    top::Finding {
        project: PROJECT,
        number: FINDING,
        kind: top::FindingKind::Qa,
        severity: top::Severity::Medium,
        area: None,
        state: top::FindingState::New,
        title: b"Checkout opens".as_slice().into(),
        body: b"The checkout does not open".as_slice().into(),
        filer: top::Filer::Party(OWNER),
        at: world.wall(),
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        seen: None,
        blame: None,
        cleared: None,
        repair: None,
        escalation: None,
        holding: Some(top::findings::FindingHolding::unassigned(world.wall())),
    }
}

fn test() -> top::ClaimTest {
    top::ClaimTest { repository: REPO, id: TEST.into() }
}

fn claiming_landing() -> World {
    let mut world = gate_world();
    world.store_before_restart(top::Stored::Finding(qa(&world)));
    world.restart();
    world.produce(CLAIMING_BRANCH);
    landings::ready_change_claiming(
        &mut world,
        CHANGE,
        CLAIMING_BRANCH,
        MAIN,
        Box::new([top::ChangeClaim { finding: FINDING, test: Some(test()) }]),
    );
    register(&mut world, CHANGE, LANDING);
    landings::drive_landing(&mut world, LANDING);
    world
}

fn register(world: &mut World, change: u64, landing: u64) {
    let mut row = landings::landing_row(world.change(change));
    row.landing.task = landing;
    row.landing.round = landing::Round::new(format!("temper/1/l{landing}").into_bytes().into_boxed_slice());
    row.landing.members[0].branch.clone_from(&row.landing.round.branch);
    landings::register(world, row);
}

fn successor(world: &mut World, path: &[u8], contents: &[u8]) {
    world.external(raw::Op::Git(raw::Git::Create { branch: NEXT_BRANCH.into(), commit: world.branch(MAIN) }), PRODUCER);
    world.push_file(NEXT_BRANCH, path, contents);
    landings::ready_change(world, NEXT_CHANGE, NEXT_BRANCH);
    register(world, NEXT_CHANGE, NEXT_LANDING);
}

fn finding(world: &World) -> &top::Finding {
    world.finding_row(PROJECT, FINDING)
}

fn artifact_count(calls: &[api::Op]) -> usize {
    calls.iter().filter(|op| matches!(op, api::Op::Read(api::Read::Artifact { .. }))).count()
}

fn assert_waiting(world: &World) {
    let finding = finding(world);
    let claim = finding.claim.as_ref().expect("integrated claim");
    assert_eq!(
        (finding.state, finding.closed(), claim.sources.as_ref()),
        (top::FindingState::Claimed, false, &[Box::from(GATE)][..])
    );
    assert!(claim.missed.is_empty());
}

fn assert_returned(world: &World, why: &[u8]) {
    let finding = finding(world);
    assert_eq!(
        (finding.state, finding.claims, &finding.claim, finding.why.as_deref()),
        (top::FindingState::New, CLAIM, &None, Some(why))
    );
}

#[test]
fn a_gate_pass_proves_the_claim_without_holding_the_landing() {
    let mut world = claiming_landing();
    world.push_file(MAIN, b"base-update", b"base moved after the integration");
    successor(&mut world, b"checkout", b"another change");
    world.script_artifact(PASS, true);
    landings::drive_landing(&mut world, NEXT_LANDING);
    assert_eq!(world.landing(NEXT_LANDING).landing.phase, landing::Phase::Landed);
    assert_waiting(&world);
    assert_eq!(world.release_artifacts(), 1, "the landing ended with its gate's report still in flight");
    world.run_for(ANSWER_SECONDS);
    let Some(top::Stored::Finding(row)) = world.stored().get(&top::Key::Finding { project: PROJECT, number: FINDING })
    else {
        panic!("the stored finding")
    };
    let proved = row.proved.as_ref().expect("passing gate proved the claim");
    assert_eq!(proved.claim, CLAIM);
    assert_eq!(
        proved.evidence,
        top::ProofEvidence::Run(top::ProvedRun { source: GATE.into(), run: SECOND_RUN, test: TEST.into() })
    );
    let integrated = row.claim.as_ref().expect("claim").integrated.expect("integration");
    assert!(integrated.at < proved.at && proved.at <= world.wall());
    assert!(row.closed());
}

#[test]
fn a_gate_failure_returns_the_claim_with_its_test() {
    let mut world = claiming_landing();
    world.take_calls();
    successor(&mut world, FAILURE_PATH, TEST);
    let left = clean_steps(&mut world, NEXT_LANDING, NEXT_LANDING * 1000)
        .find(|decision| matches!(decision, landing::Decision::Leave { .. }))
        .expect("the failing gate leaves its member for repair");
    assert!(matches!(left, landing::Decision::Leave { why: landing::Leave::Failed { gate: 0, .. }, .. }));
    assert_returned(&world, b"its test checkout.opens failed in gate run 2");
    assert_eq!(artifact_count(&world.take_calls()), 1, "the refusal's artifact also judges the claim");
}

#[test]
fn a_gate_that_omits_the_test_returns_the_claim() {
    let mut world = claiming_landing();
    successor(&mut world, b"checkout", b"another change");
    world.script_artifact(OTHER, false);
    landings::drive_landing(&mut world, NEXT_LANDING);
    assert_returned(&world, b"its test checkout.opens is not in gate run 2");
}

#[test]
fn the_candidate_cannot_stand_in_for_its_base() {
    let mut world = gate_world();
    world.produce(CLAIMING_BRANCH);
    let candidate = translate::commit(world.branch(CLAIMING_BRANCH));
    let at = world.wall();
    world.store_before_restart(top::Stored::Finding(top::Finding {
        state: top::FindingState::Claimed,
        claims: CLAIM,
        claim: Some(top::FindingClaim {
            number: CLAIM,
            change: CHANGE,
            pull: None,
            repository: REPO,
            branch: MAIN.into(),
            commits: Box::new([candidate]),
            test: Some(test()),
            integrated: Some(top::ClaimIntegration { commit: candidate, at }),
            sources: Box::new([GATE.into()]),
            missed: Box::new([]),
        }),
        ..qa(&world)
    }));
    world.restart();
    landings::ready_change(&mut world, CHANGE, CLAIMING_BRANCH);
    register(&mut world, CHANGE, LANDING);
    world.script_artifact(PASS, false);
    landings::drive_landing(&mut world, LANDING);
    assert_waiting(&world);
    assert_eq!(artifact_count(&world.take_calls()), 0, "the base must hold the integration before reading its report");
}

#[test]
fn a_receipt_without_a_run_judges_no_waiting_claim() {
    let mut world = claiming_landing();
    world.take_calls();
    successor(&mut world, b"docs/guide.md", b"only the ignored tree changed");
    world.script_artifact(PASS, false);
    landings::drive_landing(&mut world, NEXT_LANDING);
    assert_waiting(&world);
    let calls = world.take_calls();
    assert!(!calls.iter().any(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))));
    assert_eq!(artifact_count(&calls), 0);
}

#[test]
fn the_claiming_landing_reads_no_report_on_a_pass() {
    let mut world = claiming_landing();
    assert_eq!(artifact_count(&world.take_calls()), 0, "no integrated claim was waiting on the run");
}
