//! A `JUnit` gate's run judges an integrated claim.
use super::*;
use crate::findings::{ClaimIntegration, ClaimTest, FileFinding, FindingClaim};
use crate::{Filer, Finding, FindingKind, FindingState, ProofEvidence, ProvedRun, Severity};
use skein_forge::api::{self, Answer, Error, Op, Read};
use skein_lib::{List, Token};
use temper_engine_domain_forge_tiers::Format;

const PROJECT: u32 = 5;
const CLAIM: u32 = 1;
const GATE: &[u8] = b"gate";
const TEST: &[u8] = b"checkout.opens";
const RUN_NUMBER: u64 = 8;
const OLDER: api::Commit = [9; 32];
const PASS: &[u8] = br#"<testsuite><testcase classname="checkout" name="opens"/></testsuite>"#;
const FAIL: &[u8] = br#"<testsuite><testcase classname="checkout" name="opens"><failure/></testcase></testsuite>"#;
const OTHER: &[u8] = br#"<testsuite><testcase classname="checkout" name="locks"/></testsuite>"#;

/// How the scripted forge answers the reads a gate's run makes.
struct Script {
    report: Result<Answer, Error>,
    /// How far the gate's base is behind the claim's integration, when asked.
    behind: u64,
}

fn file(d: &mut Domain) -> Finding {
    let call = FileFinding {
        project: PROJECT,
        kind: FindingKind::Qa,
        severity: Severity::Medium,
        area: None,
        title: b"Checkout opens".as_slice().into(),
        body: b"The checkout does not open".as_slice().into(),
        proof: None,
        proof_why: None,
    };
    let write = d.prepare_file_finding(&LIMITS, env().wall, Filer::Party(7), call).expect("a finding");
    let row = write.row.clone();
    d.commit_finding(&LIMITS, write, &mut Queue::uncapped());
    row
}

/// A gate reading `JUnit`, a failed or passed run of it and a claim, integrated or not, waiting on it.
fn claiming(integrated: Option<api::Commit>, passed: bool) -> (Domain, ReceiptKey, api::Run, u32) {
    let report = GateReport {
        artifact: b"report".as_slice().into(),
        format: Format::Junit,
        fuzzy: None,
        matched: None,
        rest: None,
    };
    let (mut d, key, mut run) = reporting_gate_with(Some(report), true, policy::Project::DEFAULT.gate_retries);
    if passed {
        run.conclusion = Some(api::Conclusion::Success);
        run.jobs[0].conclusion = Some(api::Conclusion::Success);
        run.jobs[0].step = None;
    }
    let mut row = file(&mut d);
    row.state = FindingState::Claimed;
    row.claims = CLAIM;
    row.claim = Some(FindingClaim {
        number: CLAIM,
        change: fixtures::CHANGE,
        pull: None,
        repository: REPO,
        branch: b"main".as_slice().into(),
        commits: Box::new([integrated.unwrap_or(OLDER)]),
        test: Some(ClaimTest { repository: REPO, id: TEST.into() }),
        integrated: match integrated {
            Some(commit) => Some(ClaimIntegration { commit, at: env().wall }),
            None => None,
        },
        sources: Box::new([GATE.into()]),
        missed: Box::new([]),
    });
    let number = row.number;
    outputs(&mut d, Event::Restore { record: Stored::Finding(row) });
    (d, key, run, number)
}

fn next_call(d: &mut Domain, decided: bool) -> Option<(Token, Op)> {
    if !decided {
        return Some(fixtures::next_call(d));
    }
    for request in ready(d) {
        if let Request::Call { call, op, .. } = request {
            return Some((call, op));
        }
    }
    None
}

/// The landing's decision on the run, and every read made until the domain asks for no more.
fn judge(d: &mut Domain, run: &api::Run, script: &Script) -> (policy::Decision, Box<[Read]>, u32) {
    let mut reads = List::uncapped();
    let mut decision = None;
    let mut decided_after = 0_u32;
    for _ in 0..32_u32 {
        let Some((call, op)) = next_call(d, decision.is_some()) else { break };
        if let Op::Read(read) = &op {
            reads.push(read.clone()).expect("uncapped");
        }
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Ok(Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD }))
            }
            Op::Read(Read::Commits { .. }) => Ok(Answer::Commits { commits: Box::new([]), more: false }),
            Op::Read(Read::Pull { number, .. }) => {
                let mut pull = fixtures::open_pull();
                pull.number = number;
                Ok(Answer::Pull(pull))
            }
            Op::Read(Read::Reviews { .. }) => Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
            Op::Read(Read::Runs { .. }) => Ok(Answer::Runs { runs: Box::new([run.clone()]), more: false }),
            Op::Read(Read::Run { .. }) => Ok(Answer::Run(run.clone())),
            Op::Read(Read::Job { .. }) => Err(Error::Missing),
            Op::Read(Read::Artifact { .. }) => script.report.clone(),
            Op::Read(Read::Compare { before, after }) => Ok(Answer::Compare {
                before,
                after,
                ahead: 0,
                behind: script.behind,
                files: Box::new([]),
                changed: 0,
                base: None,
            }),
            Op::Read(_) | Op::Write(_) => panic!("an unexpected gate call: {op:?}"),
        };
        for request in fixtures::answer(d, call, answer) {
            if let Request::LandingDecision { decision: next, .. } = request {
                decision = Some(next);
                decided_after = reads.len();
            }
        }
    }
    (decision.expect("the landing decides on the run"), reads.into_boxed(), decided_after)
}

fn report(bytes: &[u8]) -> Script {
    Script {
        report: Ok(Answer::File {
            head: fixtures::HEAD,
            path: b"report".as_slice().into(),
            bytes: bytes.into(),
            truncated: false,
        }),
        behind: 0,
    }
}

fn compares(reads: &[Read]) -> u32 {
    let mut count = 0_u32;
    for read in reads {
        if let Read::Compare { .. } = read {
            count = count.checked_add(1).expect("a few reads");
        }
    }
    count
}

fn artifacts(reads: &[Read]) -> u32 {
    let mut count = 0_u32;
    for read in reads {
        if let Read::Artifact { .. } = read {
            count = count.checked_add(1).expect("a few reads");
        }
    }
    count
}

fn assert_waiting(d: &Domain, number: u32) {
    let row = d.finding(PROJECT, number).expect("the finding");
    let claim = row.claim.as_ref().expect("integrated claim");
    assert_eq!(
        (row.state, row.closed(), claim.sources.as_ref()),
        (FindingState::Claimed, false, &[Box::from(GATE)][..])
    );
    assert!(claim.missed.is_empty());
}

fn assert_returned(d: &Domain, number: u32, why: &[u8]) {
    let row = d.finding(PROJECT, number).expect("the finding");
    assert_eq!((row.state, row.claims, &row.claim, row.why.as_deref()), (FindingState::New, CLAIM, &None, Some(why)));
}

#[test]
fn a_gate_pass_proves_the_claim_without_holding_the_landing() {
    // The base holds the integration as it is, or a comparison finds it contained.
    for integrated in [fixtures::BASE, OLDER] {
        let (mut d, _, run, number) = claiming(Some(integrated), true);
        begin_reporting_gate(&mut d, 91);
        let (decision, reads, decided_after) = judge(&mut d, &run, &report(PASS));
        assert!(
            !matches!(
                decision,
                policy::Decision::Retry { .. } | policy::Decision::Hold(_) | policy::Decision::Leave { .. }
            ),
            "the landing goes on: {decision:?}"
        );
        assert_eq!(artifacts(&reads), 1, "the report is read once, for the claim only");
        assert_eq!(
            artifacts(&reads[..skein_lib::usize_of(decided_after)]),
            0,
            "the landing decides before the claim's report is read"
        );
        assert_eq!(compares(&reads), u32::from(integrated == OLDER), "{integrated:?}");
        let row = d.finding(PROJECT, number).expect("the finding");
        let proved = row.proved.as_ref().expect("the passing gate proved the claim");
        assert_eq!((proved.claim, proved.at), (CLAIM, env().wall));
        assert_eq!(
            proved.evidence,
            ProofEvidence::Run(ProvedRun { source: GATE.into(), run: RUN_NUMBER, test: TEST.into() })
        );
        assert!(row.closed());
    }
}

#[test]
fn a_gate_failure_returns_the_claim_with_its_test() {
    let (mut d, _, run, number) = claiming(Some(fixtures::BASE), false);
    begin_reporting_gate(&mut d, 91);
    let (decision, reads, _) = judge(&mut d, &run, &report(FAIL));
    assert!(
        matches!(decision, policy::Decision::Leave { why: policy::Leave::Failed { gate: 0, .. }, .. }),
        "{decision:?}"
    );
    assert_returned(&d, number, b"its test checkout.opens failed in gate run 8");
    assert_eq!(artifacts(&reads), 1, "the refusal's artifact also judges the claim");
}

#[test]
fn a_gate_that_omits_the_test_returns_the_claim() {
    let (mut d, _, run, number) = claiming(Some(fixtures::BASE), true);
    begin_reporting_gate(&mut d, 91);
    judge(&mut d, &run, &report(OTHER));
    assert_returned(&d, number, b"its test checkout.opens is not in gate run 8");
}

#[test]
fn a_base_that_does_not_hold_the_integration_leaves_the_claim_unread() {
    // The candidate cannot stand in for its base: the comparison finds the integration not below it.
    let (mut d, _, run, number) = claiming(Some(OLDER), true);
    begin_reporting_gate(&mut d, 91);
    let (_, reads, _) = judge(&mut d, &run, &Script { behind: 1, ..report(PASS) });
    assert_waiting(&d, number);
    assert_eq!(artifacts(&reads), 0, "the base must hold the integration before its report is read");
    assert_eq!(compares(&reads), 1, "the base is compared with the integration");
}

#[test]
fn a_receipt_without_a_run_judges_no_waiting_claim() {
    let (mut d, key, run, number) = claiming(Some(fixtures::BASE), true);
    d.landing.flights.remove(&key);
    let row = d.landing.rows.get_mut(&61).expect("landing");
    row.follows = None;
    row.landing.members[0].gates[0].proof = policy::Proof::Keyed { key: key.key };
    row.landing.members[0].gates[0].posted = policy::Posted::Nothing;
    let receipt = Receipt {
        report: ReceiptReport::Unset,
        base: None,
        jobs: Box::new([]),
        logs: Box::new([]),
        failures: None,
        passed: true,
        run: ReceiptRun { id: run.id, number: run.number, url: run.url.clone() },
        candidate: run.commit,
        ended: env().wall,
    };
    outputs(&mut d, Event::Restore { record: Stored::Receipt { key, receipt } });
    begin_reporting_gate(&mut d, 91);
    // Any write, a dispatch included, fails the script: the receipt is taken as it is.
    let (decision, reads, _) = judge(&mut d, &run, &report(PASS));
    assert_eq!(decision, policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Received });
    assert_eq!(artifacts(&reads), 0);
    assert_waiting(&d, number);
}

#[test]
fn a_gate_run_before_the_claim_is_integrated_reads_no_report_on_a_pass() {
    let (mut d, _, run, number) = claiming(None, true);
    begin_reporting_gate(&mut d, 91);
    let (_, reads, _) = judge(&mut d, &run, &report(PASS));
    assert_eq!(artifacts(&reads), 0, "no integrated claim was waiting on the run");
    let row = d.finding(PROJECT, number).expect("the finding");
    assert_eq!((row.state, row.closed()), (FindingState::Claimed, false));
}
