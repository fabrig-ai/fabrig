//! Where a landing's named tests are read: one artifact of each logged tier's whole run, or why a tier has none.
use super::*;
use crate::test_results::{Artifact, Evidence};

const RESULTS: &[u8] = b"results";
const COMMIT: api::Commit = [9; 32];
const BOUND: u32 = 4096;

fn tier(name: &[u8], format: p::Format, results: Option<&[u8]>) -> Tier {
    Tier { name: name.into(), format, results: results.map(Box::from), ..browser_tier(Follows::Landing) }
}

fn whole() -> TierExecution {
    TierExecution {
        run: ReceiptRun { id: RUN, number: 3, url: b"https://forge.example/run/71".as_slice().into() },
        commit: BASE,
    }
}

fn logged(verdict: LoggedVerdict) -> LoggedTier {
    LoggedTier { tier: b"slow".as_slice().into(), verdict }
}

/// A project whose tiers are `tiers`, and a landing at `COMMIT` that its log keeps with `entries`.
fn domain_with(tiers: Box<[Tier]>, entries: Box<[LoggedTier]>) -> Domain {
    let mut d = restoring(None);
    configure_tiers(&mut d, tiers);
    let landing = LoggedLanding {
        commit: COMMIT,
        branch: b"main".as_slice().into(),
        at: env().wall,
        changes: Box::new([]),
        tiers: entries,
        checks: None,
    };
    let record = Stored::LandingLog(LandingLog {
        repository: REPO,
        landings: Box::new([landing]),
        recent_main: None,
        attempts: Box::new([]),
    });
    outputs(&mut d, Event::Restore { record });
    d
}

fn evidence(d: &Domain) -> Vec<(Box<[u8]>, Evidence)> {
    let ids: Box<[p::TestId]> = Box::new([b"suite.P".as_slice().into()]);
    let results = d.named_test_sources(REPO, COMMIT, ids.clone()).expect("a logged landing");
    assert_eq!(results.tests, ids);
    results.entries.into_vec().into_iter().map(|entry| (entry.tier, entry.evidence)).collect()
}

fn artifact(run: u64, name: &[u8]) -> Evidence {
    Evidence::Artifact(Box::new(Artifact { run, whole: whole(), name: name.into(), observed: None }))
}

#[test]
fn a_tiers_logged_verdict_and_settings_choose_where_its_named_tests_are_read() {
    let judged = |whole: Option<TierExecution>| LoggedVerdict::Cleared { run: 2, whole };
    let red = LoggedVerdict::Red { run: 2, whole: Some(whole()), failing: Some(1), tests: Box::new([]), many: None };
    let rows: Vec<(&str, Tier, LoggedVerdict, Evidence)> = vec![
        (
            "a JUnit tier reads its artifact",
            tier(b"slow", p::Format::Junit, None),
            judged(Some(whole())),
            artifact(2, b"report"),
        ),
        (
            "the results artifact it names comes before its artifact",
            tier(b"slow", p::Format::Junit, Some(RESULTS)),
            judged(Some(whole())),
            artifact(2, RESULTS),
        ),
        (
            "a red landing's tier reads the same whole run",
            tier(b"slow", p::Format::Junit, Some(RESULTS)),
            red,
            artifact(2, RESULTS),
        ),
        (
            "a lines tier that names no results has no test results to read",
            tier(b"slow", p::Format::Lines, None),
            judged(Some(whole())),
            Evidence::NoJunit,
        ),
        (
            "a lines tier that names results reads them",
            tier(b"slow", p::Format::Lines, Some(RESULTS)),
            judged(Some(whole())),
            artifact(2, RESULTS),
        ),
        (
            "a landing its tier has not judged",
            tier(b"slow", p::Format::Junit, None),
            LoggedVerdict::Verifying,
            Evidence::Verifying,
        ),
        (
            "a judged run that kept no whole run",
            tier(b"slow", p::Format::Junit, None),
            judged(None),
            Evidence::NoWhole(2),
        ),
        (
            "a tier the project no longer configures",
            tier(b"other", p::Format::Junit, None),
            judged(Some(whole())),
            Evidence::NotConfigured,
        ),
    ];
    for (case, configured, verdict, expected) in rows {
        let d = domain_with(Box::new([configured]), Box::new([logged(verdict)]));
        assert_eq!(evidence(&d), [(Box::from(b"slow".as_slice()), expected)], "{case}");
    }
}

#[test]
fn a_landing_the_log_does_not_keep_has_no_named_outcomes() {
    let d = domain_with(
        Box::new([tier(b"slow", p::Format::Junit, Some(RESULTS))]),
        Box::new([logged(LoggedVerdict::Cleared { run: 2, whole: Some(whole()) })]),
    );
    assert_eq!(d.named_test_sources(REPO, [0x93; 32], Box::new([b"suite.P".as_slice().into()])), None);
}

#[test]
fn an_artifact_is_read_by_its_whole_runs_id_not_its_number() {
    let d = domain_with(
        Box::new([tier(b"slow", p::Format::Junit, Some(RESULTS))]),
        Box::new([logged(LoggedVerdict::Cleared { run: 2, whole: Some(whole()) })]),
    );
    let Some((_, Evidence::Artifact(source))) = evidence(&d).pop() else { panic!("an artifact source") };
    assert_eq!(source.read(BOUND), api::Read::Artifact { run: RUN, name: RESULTS.into(), max_bytes: BOUND });
}
