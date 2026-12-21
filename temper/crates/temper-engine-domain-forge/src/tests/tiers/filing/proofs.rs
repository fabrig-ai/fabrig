//! A tier verdict judges a finding's integrated claim by the whole report, and counts a flake's opportunities.
use super::*;
use crate::findings::{ClaimIntegration, ClaimTest, FileFinding, FindingClaim, FindingProved, MissedSource};
use crate::{ChangeClaim, FindingProof, FlakeRate, FlakeTrials, ProofEvidence, ProvedRun};

const TEST: &[u8] = b"suite.findings::claimed";
const SECOND: &[u8] = b"second";
const OLDER: api::Commit = [4; 32];
const PASS: &[u8] = br"<testsuite><testcase classname='suite' name='findings::claimed'/></testsuite>";
const ABSENT: &[u8] = br"<testsuite><testcase name='other'/></testsuite>";
const SKIPPED: &[u8] = br"<testsuite><testcase name='other'/><testcase classname='suite' name='findings::claimed'><skipped/></testcase></testsuite>";
const CUT: &[u8] = br"<testsuite><testcase name='other'/><testcase classname='suite' name='findings::clai";
const FAILED: &[u8] =
    br"<testsuite><testcase classname='suite' name='findings::claimed'><failure/></testcase></testsuite>";
const ONE_CASE: &[u8] = br"<testsuite><testcase name='a::one'/></testsuite>";
const BOTH_CASES: &[u8] = br"<testsuite><testcase name='a::one'/><testcase name='a::two'/></testsuite>";
const BOTH_FAILED: &[u8] =
    br"<testsuite><testcase name='a::one'><failure/></testcase><testcase name='a::two'/></testsuite>";
const CLAIM: u32 = 1;

/// A landed project whose tier reads a `JUnit` report and has judged a whole run of `failing` tests.
fn judging(failing: p::Failures) -> Domain {
    // A failing whole run is judged after its rerun of the failed ids.
    let part = match &failing {
        p::Failures::Tests(ids) if !ids.is_empty() => p::Part::Rerun { failed: ids.clone() },
        p::Failures::Tests(_) | p::Failures::Many => p::Part::Whole,
    };
    judging_after(part, failing)
}

fn judging_after(part: p::Part, failing: p::Failures) -> Domain {
    let mut d = landed(pending(Box::new([p::Landing { commit: NEXT_TIP, key: NEXT_TIP }]), part, failing));
    configure_tiers(&mut d, Box::new([Tier { format: p::Format::Junit, ..browser_tier(Follows::Landing) }]));
    let row = d.tiers.get_mut(&(REPO, TIER.into())).unwrap();
    row.whole_run = Some(RUN);
    // Run 1 was the baseline; this is the second.
    row.record.sequence = 1;
    row.record.run.as_mut().unwrap().number = 2;
    d
}

pub(super) fn file(d: &mut Domain, kind: FindingKind) -> Finding {
    let call = FileFinding {
        project: 5,
        kind,
        severity: Severity::High,
        area: None,
        title: b"Finding to fix".as_slice().into(),
        body: Box::new([]),
        proof: None,
        proof_why: None,
    };
    let write = d.prepare_file_finding(&LIMITS, env().wall, Filer::Party(7), call).unwrap();
    let row = write.row.clone();
    d.commit_finding(&LIMITS, write, &mut Queue::uncapped());
    row
}

/// A claimed QA finding, integrated at `commit`, waiting on `sources`.
fn claimed(d: &mut Domain, commit: api::Commit, sources: &[&[u8]]) -> u32 {
    let mut row = file(d, FindingKind::Qa);
    row.state = FindingState::Claimed;
    row.claims = CLAIM;
    row.claim = Some(FindingClaim {
        number: CLAIM,
        change: CHANGE,
        pull: None,
        repository: REPO,
        branch: b"main".as_slice().into(),
        commits: Box::new([commit]),
        test: Some(ClaimTest { repository: REPO, id: TEST.into() }),
        integrated: Some(ClaimIntegration { commit, at: env().wall }),
        sources: sources.iter().copied().map(Box::from).collect(),
        missed: Box::new([]),
    });
    let number = row.number;
    outputs(d, Event::Restore { record: Stored::Finding(row) });
    number
}

/// The verdict's decision, with each forge read it makes answered by `answer`.
fn verdict(d: &mut Domain, answer: &mut dyn FnMut(&mut Domain, &api::Read) -> Result<api::Answer, api::Error>) {
    for entry in RELEASE..RELEASE + 6 {
        settled_step(d, entry, false);
        if d.tier_ops.reads.is_empty() {
            return;
        }
        let (call, op) = fixtures::next_at(d, &env());
        let api::Op::Read(read) = op else { panic!("a read: {op:?}") };
        // A failing verdict also reads its run and logs for its filings: those are not the proofs'.
        let result = match read {
            api::Read::Run { .. } | api::Read::Job { .. } => Err(api::Error::Missing),
            read => answer(d, &read),
        };
        fixtures::answer_at(d, &env(), call, result);
    }
    panic!("the verdict never settled");
}

/// A whole report that is `report`, cut or not, and a forge that holds every comparison.
fn read(report: &'static [u8], cut: bool) -> impl FnMut(&mut Domain, &api::Read) -> Result<api::Answer, api::Error> {
    move |_, read| match read {
        api::Read::Artifact { .. } => Ok(api::Answer::File {
            head: NEXT_TIP,
            path: b"report.xml".as_slice().into(),
            bytes: report.into(),
            truncated: cut,
        }),
        api::Read::Compare { before, after } => Ok(compared(*before, *after, 0)),
        read => panic!("an unexpected read: {read:?}"),
    }
}

fn compared(before: api::Commit, after: api::Commit, behind: u64) -> api::Answer {
    api::Answer::Compare { before, after, ahead: 0, behind, files: Box::new([]), changed: 0, base: None }
}

fn claim_of(d: &Domain, number: u32) -> &FindingClaim {
    d.finding(5, number).unwrap().claim.as_ref().expect("the claim stays")
}

fn assert_waiting(d: &Domain, number: u32) {
    let row = d.finding(5, number).unwrap();
    assert_eq!((row.state, row.closed(), &row.proved), (FindingState::Claimed, false, &None), "{row:?}");
}

fn assert_back(d: &Domain, number: u32, why: &[u8]) {
    let row = d.finding(5, number).unwrap();
    assert_eq!((row.state, row.claim.as_ref(), row.why.as_deref()), (FindingState::New, None, Some(why)));
}

#[test]
fn a_whole_pass_proves_the_claim_with_its_run_and_test() {
    let mut d = judging(failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    verdict(&mut d, &mut read(PASS, false));
    let row = d.finding(5, number).unwrap();
    assert_eq!((row.state, row.closed()), (FindingState::Claimed, true));
    let proved = row.proved.as_ref().expect("proved");
    assert_eq!(
        proved,
        &FindingProved {
            claim: CLAIM,
            at: env().wall,
            evidence: ProofEvidence::Run(ProvedRun { source: TIER.into(), run: 2, test: TEST.into() }),
        }
    );
}

#[test]
fn a_whole_pass_reads_the_report_once_and_a_verdict_no_claim_waits_on_reads_none() {
    let mut d = judging(failures(&[]));
    claimed(&mut d, NEXT_TIP, &[TIER]);
    let mut reads = Vec::new();
    verdict(&mut d, &mut |_, read| {
        reads.push(read.clone());
        Ok(read_pass(read))
    });
    let artifacts = reads.iter().filter(|read| matches!(read, api::Read::Artifact { .. })).count();
    assert_eq!(artifacts, 1, "{reads:?}");
    let mut idle = judging(failures(&[]));
    verdict(&mut idle, &mut |_, read| panic!("a verdict with no claim waiting reads nothing: {read:?}"));
    let mut elsewhere = judging(failures(&[]));
    claimed(&mut elsewhere, NEXT_TIP, &[SECOND]);
    verdict(&mut elsewhere, &mut |_, read| panic!("a claim waiting on another tier asks this one nothing: {read:?}"));
}

#[test]
fn a_failed_test_returns_the_finding_naming_the_run() {
    let mut d = judging(failures(&[TEST]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    let mut row = d.finding(5, number).unwrap().clone();
    row.goal = Some(CHANGE);
    row.hander = Some(Filer::Party(7));
    d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    verdict(&mut d, &mut read(FAILED, false));
    assert_back(&d, number, b"its test suite.findings::claimed failed in browser run 2");
    let row = d.finding(5, number).unwrap();
    assert!(!row.closed());
    assert_eq!((row.goal, row.hander), (None, None));
}

#[test]
fn a_rerun_verdict_reads_the_whole_run_for_proof() {
    const OTHER: &[u8] = b"other";
    const RERUN: u64 = RUN + 1;
    let mut d = judging_after(p::Part::Rerun { failed: Box::new([OTHER.into()]) }, failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    d.tiers.get_mut(&(REPO, TIER.into())).unwrap().result.as_mut().unwrap().run.id = RERUN;
    verdict(&mut d, &mut |_, read| match read {
        api::Read::Artifact { run: RUN, .. } => Ok(read_pass(read)),
        api::Read::Artifact { run: RERUN, .. } => Ok(api::Answer::File {
            head: NEXT_TIP,
            path: b"report.xml".as_slice().into(),
            bytes: ABSENT.into(),
            truncated: false,
        }),
        read => panic!("unexpected proof read: {read:?}"),
    });
    let row = d.finding(5, number).unwrap();
    assert_eq!(
        row.proved.as_ref().map(|proof| &proof.evidence),
        Some(&ProofEvidence::Run(ProvedRun { source: TIER.into(), run: 2, test: TEST.into() }))
    );
}

#[test]
fn a_whole_report_without_the_test_returns_the_finding_listed_or_skipped_alike() {
    for report in [ABSENT, SKIPPED] {
        let mut d = judging(failures(&[]));
        let number = claimed(&mut d, NEXT_TIP, &[TIER]);
        verdict(&mut d, &mut read(report, false));
        assert_back(&d, number, b"its test suite.findings::claimed is not in browser run 2");
    }
}

#[test]
fn a_report_cut_before_the_test_is_no_evidence_either_way() {
    let mut d = judging(failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    verdict(&mut d, &mut read(CUT, true));
    assert_waiting(&d, number);
    assert_eq!(claim_of(&d, number).missed.as_ref(), []);
    // A cut report that did list the test still proves it.
    let mut d = judging(failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    verdict(&mut d, &mut read(PASS, true));
    assert!(d.finding(5, number).unwrap().proved.is_some());
}

#[test]
fn a_miss_waits_for_the_claims_other_sources() {
    let mut d = judging(failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER, SECOND]);
    verdict(&mut d, &mut read(ABSENT, false));
    assert_waiting(&d, number);
    assert_eq!(claim_of(&d, number).missed.as_ref(), [MissedSource { source: TIER.into(), run: Some(2) }]);
}

#[test]
fn a_many_verdict_neither_reads_nor_judges_a_claim() {
    let mut d = judging(p::Failures::Many);
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    verdict(&mut d, &mut |_, read| panic!("a many verdict reads nothing for a claim: {read:?}"));
    assert_waiting(&d, number);
    assert_eq!(claim_of(&d, number).missed.as_ref(), []);
}

#[test]
fn a_tip_older_than_the_integration_does_not_judge_the_claim() {
    for (behind, proved) in [(1, false), (0, true)] {
        let mut d = judging(failures(&[]));
        let number = claimed(&mut d, OLDER, &[TIER]);
        let mut reads = Vec::new();
        verdict(&mut d, &mut |_, read| {
            reads.push(read.clone());
            match read {
                api::Read::Compare { before, after } => Ok(compared(*before, *after, behind)),
                read => Ok(read_pass(read)),
            }
        });
        assert_eq!(reads.first(), Some(&api::Read::Compare { before: OLDER, after: NEXT_TIP }));
        assert_eq!(reads.len(), if proved { 2 } else { 1 }, "an older tip reads no report: {reads:?}");
        assert_eq!(d.finding(5, number).unwrap().proved.is_some(), proved);
    }
}

fn read_pass(read: &api::Read) -> api::Answer {
    assert!(matches!(read, api::Read::Artifact { .. }), "{read:?}");
    api::Answer::File { head: NEXT_TIP, path: b"report.xml".as_slice().into(), bytes: PASS.into(), truncated: false }
}

#[test]
fn an_in_flight_verdict_cannot_judge_a_replacement_claim() {
    let mut d = judging(failures(&[]));
    let number = claimed(&mut d, NEXT_TIP, &[TIER]);
    verdict(&mut d, &mut |d, read| {
        // A second claim replaces the first while the report is being read.
        let mut row = d.finding(5, number).unwrap().clone();
        row.claims = 2;
        row.claim.as_mut().unwrap().number = 2;
        d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
        Ok(read_pass(read))
    });
    assert_waiting(&d, number);
    assert_eq!(claim_of(&d, number).number, 2);
    assert_eq!(claim_of(&d, number).missed.as_ref(), []);
}

#[test]
fn a_tier_the_project_no_longer_configures_is_a_miss_for_each_claim_waiting_on_it() {
    for (sources, back) in [(&[SECOND][..], true), (&[TIER, SECOND][..], false)] {
        let mut d = judging(failures(&[]));
        let mut gone = row(&d).clone();
        gone.tier = SECOND.into();
        d.tiers.insert((REPO, SECOND.into()), gone).unwrap();
        let number = claimed(&mut d, NEXT_TIP, sources);
        crate::tiers::watch(&mut d, &env(), &mut Queue::uncapped());
        if back {
            assert_back(&d, number, b"its tier second is gone");
        } else {
            assert_waiting(&d, number);
            assert_eq!(claim_of(&d, number).missed.as_ref(), [MissedSource { source: SECOND.into(), run: None }]);
        }
    }
}

#[test]
fn a_trial_landing_is_eligible_only_after_both_tiers_clear() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let at = env().wall;
    let cleared = LoggedVerdict::Cleared { run: 2, whole: None };
    for (first, second, expected) in [
        (LoggedVerdict::Verifying, LoggedVerdict::Verifying, None),
        (cleared.clone(), LoggedVerdict::Verifying, None),
        (cleared.clone(), cleared, Some((NEXT_TIP, at))),
    ] {
        let log = LandingLog {
            repository: REPO,
            recent_main: None,
            attempts: Box::new([]),
            landings: Box::new([LoggedLanding {
                commit: NEXT_TIP,
                branch: b"main".as_slice().into(),
                at,
                changes: Box::new([]),
                tiers: Box::new([
                    LoggedTier { tier: TIER.into(), verdict: first },
                    LoggedTier { tier: SECOND.into(), verdict: second },
                ]),
                checks: None,
            }]),
        };
        outputs(&mut d, Event::Restore { record: Stored::LandingLog(log) });
        assert_eq!(d.cleared_trial_landing(REPO, at, None), expected);
    }
}

/// A flake filed at run 1 over `a::one` and `a::two`, its rate one failure of one opportunity.
fn flaking(d: &mut Domain) -> u32 {
    let mut row = kept(d, signature(&[A, B], false), FindingKind::Flake);
    row.title = b"2 tests flaked in browser run 1".as_slice().into();
    outputs(d, Event::Restore { record: Stored::Finding(row.clone()) });
    assert_eq!(row.rate, Some(FlakeRate { failed: 1, opportunities: 1, frozen: false }));
    row.number
}

fn rate(d: &Domain, number: u32) -> FlakeRate {
    d.finding(5, number).unwrap().rate.expect("a flake's rate")
}

#[test]
fn a_flake_counts_an_opportunity_only_when_the_whole_report_lists_all_its_ids() {
    let one = FlakeRate { failed: 1, opportunities: 1, frozen: false };
    let counted = FlakeRate { opportunities: 2, ..one };
    let cut_after_both: &'static [u8] = br"<testsuite><testcase name='a::one'/><testcase name='a::two'/>";
    let cut_inside_second: &'static [u8] = br"<testsuite><testcase name='a::one'/><testcase name='a::two'";
    for (report, cut, expected) in [
        (BOTH_CASES, false, counted),
        (ONE_CASE, false, one),
        (cut_inside_second, true, one),
        (cut_after_both, true, counted),
        (BOTH_FAILED, false, FlakeRate { failed: 2, ..counted }),
    ] {
        let mut d = judging(failures(&[]));
        let number = flaking(&mut d);
        verdict(&mut d, &mut read(report, cut));
        assert_eq!(rate(&d, number), expected, "{}", String::from_utf8_lossy(report));
    }
}

#[test]
fn a_failure_counts_once_whether_or_not_its_rerun_passes() {
    // Verdict 2 saw a::one fail in the whole run: it failed in the rerun too, or only the rerun passed it.
    let rerun = || p::Part::Rerun { failed: Box::new([A.into()]) };
    for failing in [failures(&[A]), failures(&[])] {
        let mut d = judging_after(rerun(), failing.clone());
        let number = flaking(&mut d);
        verdict(&mut d, &mut read(BOTH_FAILED, false));
        let expected = FlakeRate { failed: 2, opportunities: 2, frozen: false };
        assert_eq!(rate(&d, number), expected, "a verdict failing {failing:?}");
    }
}

#[test]
fn a_many_verdict_and_a_frozen_rate_count_nothing() {
    let mut d = judging(p::Failures::Many);
    let number = flaking(&mut d);
    verdict(&mut d, &mut |_, read| panic!("a many verdict reads nothing for a flake: {read:?}"));
    assert_eq!(rate(&d, number), FlakeRate { failed: 1, opportunities: 1, frozen: false });
    let mut d = judging(failures(&[]));
    let number = flaking(&mut d);
    let mut row = d.finding(5, number).unwrap().clone();
    row.rate = row.rate.map(|rate| FlakeRate { frozen: true, ..rate });
    d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    verdict(&mut d, &mut |_, read| panic!("a frozen flake reads no report: {read:?}"));
    assert_eq!(rate(&d, number), FlakeRate { failed: 1, opportunities: 1, frozen: true });
    assert_eq!(FindingProof::Runs, d.finding(5, number).unwrap().proof());
}

/// A change claiming `number` lands at main's tip.
fn integrate(d: &mut Domain, number: u32) -> Finding {
    let mut change = fixtures::opening_row();
    change.task = CHANGE;
    change.repository = REPO;
    change.base = b"main".as_slice().into();
    change.claims = Box::new([ChangeClaim { finding: number, test: None }]);
    crate::findings::claims::landed(d, &env(), &change, b"main", Some(MID), NEXT_TIP, &mut Queue::uncapped());
    d.finding(5, number).unwrap().clone()
}

#[test]
fn integrating_a_flake_freezes_its_rate_and_sets_its_unpinned_trials() {
    let mut d = judging(failures(&[]));
    let number = flaking(&mut d);
    let mut row = d.finding(5, number).unwrap().clone();
    row.rate = Some(FlakeRate { failed: 1, opportunities: 2, frozen: false });
    d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    let row = integrate(&mut d, number);
    let trials =
        FlakeTrials { claim: 1, pinned: None, count: 31, passed: 0, cpu_ms: 0, job: None, waited: false, log: None };
    assert_eq!(row.state, FindingState::Claimed);
    assert_eq!(
        (row.rate, row.trials.as_ref()),
        (Some(FlakeRate { failed: 1, opportunities: 2, frozen: true }), Some(&trials))
    );
}

#[test]
fn integrating_a_flake_without_a_rate_asks_the_owners() {
    let mut d = judging(failures(&[]));
    let mut row = file(&mut d, FindingKind::Flake);
    row.rate = None;
    let number = row.number;
    d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    let row = integrate(&mut d, number);
    let ask = row.ask.as_ref().expect("fallback acceptance on the integrated claim");
    assert_eq!((ask.claim, ask.asked, ask.why.as_deref()), (1, None, Some(b"its rate is unknown".as_slice())));
    assert_eq!(row.trials, None);
}
