use crate::{
    Filer, Finding, FindingCleared, FindingKind, FindingProof, FindingProved, FindingState, FlakeTrials, Holder,
    ProofChoice, ProofEvidence, ProvedPerson, Severity, findings::news_words,
};
use alloc::boxed::Box;
use skein_lib::Wall;

const PARTY: u64 = 41;
const PROJECT: u32 = 3;
const FINDING: u32 = 1;
const CLAIM: u32 = 1;
const RUN: u64 = 19;

fn finding() -> Finding {
    Finding {
        project: PROJECT,
        number: FINDING,
        kind: FindingKind::Qa,
        severity: Severity::Low,
        area: None,
        state: FindingState::New,
        title: Box::from(b"Closing a finding".as_slice()),
        body: Box::from(b"A proof keeps its result".as_slice()),
        filer: Filer::Party(PARTY),
        at: Wall::EPOCH,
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
        holding: None,
    }
}

#[test]
fn every_finding_kind_has_its_own_default_proof() {
    for (kind, expected) in [
        (FindingKind::Red, FindingProof::Runs),
        (FindingKind::Flake, FindingProof::Runs),
        (FindingKind::Qa, FindingProof::Test),
        (FindingKind::Review, FindingProof::Test),
        (FindingKind::Feedback, FindingProof::Person),
    ] {
        assert_eq!(FindingProof::default_for(kind), expected);
    }
}

#[test]
fn the_kept_proof_takes_precedence_over_the_default() {
    for (proof, expected) in [
        (Some(ProofChoice { proof: FindingProof::Person, why: None }), FindingProof::Person),
        (None, FindingProof::Test),
    ] {
        assert_eq!(Finding { proof, ..finding() }.proof(), expected);
    }
}

#[test]
fn a_finding_row_shows_the_kept_proof_and_its_why_or_the_default_of_an_old_record() {
    let eye: &[u8] = b"needs a person's eye";
    let person = |why| ProofChoice { proof: FindingProof::Person, why };
    for (kind, proof, expected, why) in [
        (FindingKind::Qa, None, FindingProof::Test, None),
        (FindingKind::Feedback, None, FindingProof::Person, None),
        (FindingKind::Red, None, FindingProof::Runs, None),
        (FindingKind::Qa, Some(person(None)), FindingProof::Person, None),
        (FindingKind::Qa, Some(person(Some(Box::from(eye)))), FindingProof::Person, Some(eye)),
    ] {
        let row = Finding { kind, proof, ..finding() }.row(Holder::Role(0));
        assert_eq!((row.proof, row.proof_why.as_deref()), (expected, why), "{kind:?}");
    }
}

#[test]
fn either_proof_evidence_or_a_clearing_closes_the_finding() {
    let evidence =
        FindingProved { claim: CLAIM, at: Wall::EPOCH, evidence: ProofEvidence::Person(ProvedPerson { party: PARTY }) };
    let clearing = FindingCleared { run: RUN, at: Wall::EPOCH };
    for (proved, cleared, expected) in [(Some(evidence), None, true), (None, Some(clearing), true), (None, None, false)]
    {
        assert_eq!(Finding { proved, cleared, ..finding() }.closed(), expected);
    }
}

#[test]
fn returned_flake_news_includes_the_reason_and_complete_log() {
    const ROOM: u32 = 512;
    const PIN: [u8; 32] = [0x12; 32];
    const COUNT: u32 = 13;
    let row = Finding {
        kind: FindingKind::Flake,
        why: Some(b"trial 2 failed at 121212121212".as_slice().into()),
        trials: Some(FlakeTrials {
            claim: CLAIM,
            pinned: Some(PIN),
            count: COUNT,
            passed: 1,
            cpu_ms: 75,
            job: None,
            waited: false,
            log: Some(b"seed 17 disagreed\nsecond line".as_slice().into()),
        }),
        ..finding()
    };
    let news = news_words(&row, true, ROOM);
    assert!(
        skein_lib::bytes::find(
            &news,
            b"\nBack: trial 2 failed at 121212121212\nTrial log:\nseed 17 disagreed\nsecond line\n"
        )
        .is_some()
    );
}

#[test]
fn a_claimed_finding_has_ended_triage() {
    assert!(FindingState::Claimed.ended());
}
