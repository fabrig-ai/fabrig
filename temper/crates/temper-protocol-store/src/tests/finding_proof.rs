//! Kept finding proof payloads (temper/docs/design/domain/finding-proofs.md, 14).
use super::{dev_layouts::Dev, fixtures, reds::finding};
use crate::records;
use skein_forge::api::Repository;
use skein_lib::{List, Wall};
use temper_engine_domain_forge_vocabulary as d;

const CLAIMS: u32 = 3;
const CHANGE: u64 = 29;
const PULL: u64 = 31;
const PARTY: u64 = 43;
const RUN: u64 = 65;
const JOB: u64 = 89;
const COMMIT: [u8; 32] = [3; 32];
const LANDING: [u8; 32] = [4; 32];
const REPOSITORY: Repository = Repository { forge: 1, repository: 2 };
const TEST_REPOSITORY: Repository = Repository { forge: 1, repository: 3 };
const TEST: &[u8] = b"workspace parse";
const SOURCE: &[u8] = b"nightly";
const MISSED: &[u8] = b"focused";
const INTEGRATED: Wall = Wall::from_nanos(42);
const ASKED: Wall = Wall::from_nanos(55);
const PROVED: Wall = Wall::from_nanos(63);
const TRIALS: u32 = 8;

fn proof_payload() -> d::Finding {
    d::Finding {
        proof: Some(d::ProofChoice {
            proof: d::FindingProof::Person,
            why: Some(b"Needs a human check".as_slice().into()),
        }),
        claims: CLAIMS,
        claim: Some(d::FindingClaim {
            number: CLAIMS,
            change: CHANGE,
            pull: Some(PULL),
            repository: REPOSITORY,
            branch: b"main".as_slice().into(),
            commits: Box::new([COMMIT, LANDING]),
            test: Some(d::ClaimTest { repository: TEST_REPOSITORY, id: TEST.into() }),
            integrated: Some(d::ClaimIntegration { commit: LANDING, at: INTEGRATED }),
            sources: Box::new([SOURCE.into(), MISSED.into()]),
            missed: Box::new([d::MissedSource { source: MISSED.into(), run: Some(RUN) }]),
        }),
        rate: Some(d::FlakeRate { failed: 3, opportunities: 20, frozen: true }),
        trials: Some(d::FlakeTrials {
            claim: CLAIMS,
            pinned: Some(LANDING),
            count: TRIALS,
            passed: 6,
            cpu_ms: 410,
            job: Some(JOB),
            waited: true,
            log: Some(b"trial failed".as_slice().into()),
        }),
        ask: Some(d::FindingAsk {
            claim: CLAIMS,
            asked: Some(PARTY),
            since: ASKED,
            due: Some(Wall::from_nanos(120)),
            raised: false,
            why: Some(b"The trial cannot run here".as_slice().into()),
        }),
        proved: Some(d::FindingProved {
            claim: CLAIMS,
            at: PROVED,
            evidence: d::ProofEvidence::Run(d::ProvedRun { source: SOURCE.into(), run: RUN, test: TEST.into() }),
        }),
        ..finding()
    }
}

#[test]
fn a_finding_round_trips_every_proof_field_and_evidence_arm() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let row = proof_payload();
    for evidence in [
        row.proved.as_ref().unwrap().evidence.clone(),
        d::ProofEvidence::Trials(d::ProvedTrials { count: TRIALS, commit: LANDING, cpu_ms: 410 }),
        d::ProofEvidence::Person(d::ProvedPerson { party: PARTY }),
    ] {
        let stored = d::Stored::Finding(d::Finding {
            state: d::FindingState::Claimed,
            proved: Some(d::FindingProved { claim: CLAIMS, at: PROVED, evidence }),
            ..row.clone()
        });
        assert_eq!(records::decode(&records::encode(&stored), &bounds), Ok(stored));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture constructs the preceding schema text")]
fn a_finding_without_proof_fields_reads_with_their_defaults() {
    // Derive the preceding store layout: remove the new declarations and the
    // appended fields, and keep the first four state tags unchanged.
    let current = fixtures::layouts::BINARY;
    let (beginning, proof_declarations) = current.split_once("enum FindingProof {").unwrap();
    let (_, after_proof_declarations) = proof_declarations.split_once("\nenum Filer {").unwrap();
    let older = format!("{beginning}enum Filer {{{after_proof_declarations}")
        .replacen("dropped, claimed }", "dropped }", 1)
        .replacen("finding: boxed Finding", "finding: Finding", 1);
    let (before_fields, proof_fields) = older.split_once(" proof: option FindingProofChoice = none").unwrap();
    let (_, after_fields) = proof_fields.split_once('\n').unwrap();
    let older = format!("{before_fields} }}\n{after_fields}");
    let mut previous = Dev::with_layout(&older);
    let old = previous.row(&d::Stored::Finding(proof_payload()), "finding");
    assert_eq!(previous.read(&old, "finding"), d::Stored::Finding(finding()));
}

// The full-row bound includes every option, the largest evidence arm and
// all nested buffers at the limits of store-v25.schema.
pub(super) fn with_full_proof(mut row: d::Finding) -> d::Finding {
    const WHY: usize = 200;
    const BRANCH: usize = 4096;
    const COMMITS: usize = 4;
    const TEST_ID: usize = 512;
    const SOURCES: u32 = 32;
    const SOURCE_NAME: usize = 64;
    const TRIAL_LOG: usize = 2048;
    let proof = proof_payload();
    let mut sources = List::with_capacity(SOURCES);
    let mut missed = List::with_capacity(SOURCES);
    for _ in 0..SOURCES {
        sources.push(Box::from([b's'; SOURCE_NAME].as_slice())).unwrap();
        missed.push(d::MissedSource { source: Box::new([b'm'; SOURCE_NAME]), run: Some(RUN) }).unwrap();
    }
    row.proof = Some(d::ProofChoice { proof: d::FindingProof::Test, why: Some(Box::new([b'w'; WHY])) });
    row.claims = CLAIMS;
    row.claim = Some(d::FindingClaim {
        branch: Box::new([b'b'; BRANCH]),
        commits: Box::new([COMMIT; COMMITS]),
        test: Some(d::ClaimTest { repository: TEST_REPOSITORY, id: Box::new([b't'; TEST_ID]) }),
        sources: sources.into_boxed(),
        missed: missed.into_boxed(),
        ..proof.claim.unwrap()
    });
    row.rate = proof.rate;
    row.trials = Some(d::FlakeTrials { log: Some(Box::new([b'l'; TRIAL_LOG])), ..proof.trials.unwrap() });
    row.ask = Some(d::FindingAsk { why: Some(Box::new([b'w'; WHY])), ..proof.ask.unwrap() });
    row.proved = Some(d::FindingProved {
        evidence: d::ProofEvidence::Run(d::ProvedRun {
            source: Box::new([b's'; SOURCE_NAME]),
            run: RUN,
            test: Box::new([b't'; TEST_ID]),
        }),
        ..proof.proved.unwrap()
    });
    row
}
