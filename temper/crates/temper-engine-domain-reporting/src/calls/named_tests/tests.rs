use super::NamedTestsFlight;
use alloc::boxed::Box;
use skein_forge::api::{self, Read, Repository};
use temper_engine_domain_forge::test_results::{Answer, Artifact, ArtifactRefusal, Entry, Evidence, Results};
use temper_engine_domain_forge::{ReceiptRun, TierExecution};

const REPOSITORY: Repository = Repository { forge: 1, repository: 2 };
const BOUND: u32 = 4096;
const REPORT: &[u8] = br"<testsuite><testcase classname='suite' name='P'/></testsuite>";

fn tests() -> Box<[Box<[u8]>]> {
    Box::new([b"suite.P".as_slice().into()])
}

fn artifact(tier: &[u8], run: u64, id: u64) -> Entry {
    let whole = TierExecution { run: ReceiptRun { id, number: run, url: Box::new([]) }, commit: [4; 32] };
    Entry {
        tier: tier.into(),
        evidence: Evidence::Artifact(Box::new(Artifact {
            run,
            whole,
            name: b"report".as_slice().into(),
            observed: None,
        })),
    }
}

fn entry(tier: &[u8], evidence: Evidence) -> Entry {
    Entry { tier: tier.into(), evidence }
}

fn run_read(id: u64) -> Read {
    Read::Artifact { run: id, name: b"report".as_slice().into(), max_bytes: BOUND }
}

fn report() -> api::Answer {
    api::Answer::File { head: [4; 32], path: b"report.xml".as_slice().into(), bytes: REPORT.into(), truncated: false }
}

/// What the artifact entry `at` observed: its refusal, or none where its read answered.
fn refusal(results: &Results, at: usize) -> Option<ArtifactRefusal> {
    let Evidence::Artifact(artifact) = &results.entries[at].evidence else { panic!("an artifact entry") };
    artifact.observed.as_ref().expect("the read answered").as_ref().err().cloned()
}

fn finished(flight: NamedTestsFlight) -> Results {
    let Answer::Results(results) = flight.finish() else { panic!("results") };
    results
}

#[test]
fn a_landing_whose_tiers_have_no_artifact_to_read_asks_the_forge_for_nothing() {
    let entries = Box::new([
        entry(b"a", Evidence::Verifying),
        entry(b"b", Evidence::NoWhole(3)),
        entry(b"c", Evidence::NotConfigured),
        entry(b"d", Evidence::NoJunit),
    ]);
    let results = Results { tests: tests(), entries };
    let mut flight = NamedTestsFlight::new(REPOSITORY, results.clone());
    assert_eq!(flight.read(BOUND), None);
    assert_eq!(finished(flight), results);
}

#[test]
fn one_artifact_is_read_at_a_time_in_the_order_of_the_logged_tiers() {
    let entries = Box::new([
        entry(b"verifying", Evidence::Verifying),
        artifact(b"first", 2, 91),
        entry(b"configured", Evidence::NoJunit),
        artifact(b"second", 2, 92),
    ]);
    let mut flight = NamedTestsFlight::new(REPOSITORY, Results { tests: tests(), entries });
    assert_eq!(flight.repository(), REPOSITORY);
    assert_eq!(flight.read(BOUND), Some(run_read(91)));
    flight.answered(Ok(report()));
    assert_eq!(flight.read(BOUND), Some(run_read(92)));
    flight.answered(Ok(report()));
    assert_eq!(flight.read(BOUND), None);
    let results = finished(flight);
    for at in [1, 3] {
        assert_eq!(refusal(&results, at), None);
    }
}

#[test]
fn a_refused_artifact_read_does_not_hold_the_next_tier() {
    let entries = Box::new([artifact(b"first", 2, 91), artifact(b"second", 2, 92)]);
    let mut flight = NamedTestsFlight::new(REPOSITORY, Results { tests: tests(), entries });
    assert_eq!(flight.remaining(), 2);
    assert_eq!(flight.read(BOUND), Some(run_read(91)));
    flight.answered(Err(api::Error::Missing));
    assert_eq!(flight.remaining(), 1);
    assert_eq!(flight.read(BOUND), Some(run_read(92)));
    flight.answered(Ok(report()));
    assert_eq!(flight.read(BOUND), None);
    let results = finished(flight);
    assert_eq!(refusal(&results, 0), Some(ArtifactRefusal::Forge(api::Error::Missing)));
    assert_eq!(refusal(&results, 1), None);
}
