//! Which proofs a finding's kind takes, at filing and at a change of proof.
use super::*;
use crate::{FindingProof, ProofAct, ProofChoice};

const KINDS: [FindingKind; 5] =
    [FindingKind::Qa, FindingKind::Red, FindingKind::Flake, FindingKind::Review, FindingKind::Feedback];
const PROOFS: [FindingProof; 3] = [FindingProof::Test, FindingProof::Person, FindingProof::Runs];

/// What a kind is proved by, in the words its refusal gives; none where `proof` is one of them.
fn kind_takes(kind: FindingKind, proof: FindingProof) -> Result<(), &'static str> {
    match (kind, proof) {
        (FindingKind::Red | FindingKind::Flake, FindingProof::Runs) => Ok(()),
        (FindingKind::Red, _) => Err("a red finding is proved by runs"),
        (FindingKind::Flake, _) => Err("a flake finding is proved by runs"),
        (FindingKind::Qa | FindingKind::Review | FindingKind::Feedback, FindingProof::Test | FindingProof::Person) => {
            Ok(())
        }
        (FindingKind::Qa, FindingProof::Runs) => Err("a qa finding is proved by test or person"),
        (FindingKind::Review, FindingProof::Runs) => Err("a review finding is proved by test or person"),
        (FindingKind::Feedback, FindingProof::Runs) => Err("a feedback finding is proved by person or test"),
    }
}

fn words(text: &str) -> FindingRefusal {
    FindingRefusal::Words(text.as_bytes().into())
}

fn filing(kind: FindingKind, proof: Option<FindingProof>, why: Option<&str>) -> Result<ProofChoice, FindingRefusal> {
    let proof_why = match why {
        Some(why) => Some(why.as_bytes().into()),
        None => None,
    };
    let call = FileFinding { kind, proof, proof_why, ..call() };
    let write = domain().prepare_file_finding(&LIMITS, Wall::from_nanos(1), Filer::Party(7), call)?;
    Ok(write.row.proof.expect("a filed finding keeps its proof"))
}

fn changing(kind: FindingKind, proof: FindingProof, why: &str) -> Result<Option<ProofChoice>, FindingRefusal> {
    let mut d = domain();
    let mut row = blamed_red(1, FindingState::New);
    row.kind = kind;
    d.keep_finding_row(&LIMITS, row);
    let act = Triage::Proof(ProofAct { proof, why: why.as_bytes().into() });
    let write = d.prepare_triage_finding(Filer::Party(7), TriageFinding { project: 1, number: 1, act })?;
    Ok(write.row.proof)
}

#[test]
fn filing_takes_exactly_the_proofs_of_the_kind_and_a_departure_takes_a_why() {
    for kind in KINDS {
        let default = FindingProof::default_for(kind);
        assert_eq!(filing(kind, None, None), Ok(ProofChoice { proof: default, why: None }), "{kind:?}");
        for proof in PROOFS {
            let expected = match kind_takes(kind, proof) {
                Err(refusal) => Err(words(refusal)),
                Ok(()) if proof == default => Ok(ProofChoice { proof, why: None }),
                Ok(()) => Err(words(match kind {
                    FindingKind::Qa => "a proof other than qa's default takes a why",
                    FindingKind::Review => "a proof other than review's default takes a why",
                    FindingKind::Feedback => "a proof other than feedback's default takes a why",
                    FindingKind::Red | FindingKind::Flake => unreachable!("one proof, the default"),
                })),
            };
            assert_eq!(filing(kind, Some(proof), None), expected, "{kind:?} by {proof:?}");
            // A why that sits with the default proof is dropped; one that departs is kept.
            if let Ok(choice) = filing(kind, Some(proof), Some("a reason")) {
                let kept = if proof == default { None } else { Some(b"a reason".as_slice().into()) };
                assert_eq!(choice, ProofChoice { proof, why: kept }, "{kind:?} by {proof:?} with a why");
            }
        }
    }
}

#[test]
fn filing_refuses_a_why_that_is_not_one_short_line() {
    let long = "x".repeat(201);
    for why in ["", "two\nlines", "a\u{2028}separator", "a\u{2029}separator", long.as_str()] {
        assert_eq!(
            filing(FindingKind::Qa, Some(FindingProof::Person), Some(why)),
            Err(words("proof_why: one line of 1 to 200 UTF-8 bytes")),
            "{why:?}"
        );
    }
}

#[test]
fn a_change_of_proof_takes_exactly_the_proofs_of_the_kind_and_keeps_its_why() {
    for kind in KINDS {
        for proof in PROOFS {
            let expected = match kind_takes(kind, proof) {
                Ok(()) => Ok(Some(ProofChoice { proof, why: Some(b"a reason".as_slice().into()) })),
                Err(refusal) => Err(words(refusal)),
            };
            assert_eq!(changing(kind, proof, "a reason"), expected, "{kind:?} by {proof:?}");
        }
    }
}

#[test]
fn a_change_of_proof_refuses_a_why_that_is_not_one_short_line() {
    assert_eq!(changing(FindingKind::Qa, FindingProof::Person, "two\nlines"), Err(words("why")));
}

fn triaged(row: Finding, act: Triage) -> Result<Finding, FindingRefusal> {
    let mut d = domain();
    d.keep_finding_row(&LIMITS, row);
    Ok(d.prepare_triage_finding(Filer::Party(7), TriageFinding { project: 1, number: 1, act })?.row)
}

#[test]
fn a_change_of_proof_moves_nothing_else_of_the_finding() {
    let before = Finding { kind: FindingKind::Qa, ..blamed_red(1, FindingState::New) };
    let act = Triage::Proof(ProofAct { proof: FindingProof::Person, why: b"needs a person's eye".as_slice().into() });
    let expected = Finding {
        proof: Some(ProofChoice { proof: FindingProof::Person, why: Some(b"needs a person's eye".as_slice().into()) }),
        ..before.clone()
    };
    assert_eq!(triaged(before, act), Ok(expected));
}

fn closed_by_a_person() -> Finding {
    let proved =
        FindingProved { claim: 1, at: Wall::EPOCH, evidence: ProofEvidence::Person(ProvedPerson { party: 1 }) };
    Finding { kind: FindingKind::Qa, proved: Some(proved), ..blamed_red(1, FindingState::New) }
}

#[test]
fn a_claimed_or_closed_finding_refuses_a_change_of_proof() {
    let claimed = Finding { kind: FindingKind::Qa, ..blamed_red(1, FindingState::Claimed) };
    let act = Triage::Proof(ProofAct { proof: FindingProof::Person, why: b"needs a person's eye".as_slice().into() });
    for (row, state) in [(claimed, "claimed"), (closed_by_a_person(), "closed")] {
        assert_eq!(triaged(row, act.clone()), Err(words("finding 1/1 is claimed: its proof is under way")), "{state}");
    }
}

#[test]
fn a_claimed_finding_refuses_the_triage_that_would_move_it_but_still_drops_and_blames() {
    let repair =
        RepairAct { answered: None, way: None, more: Box::new([2]), words: b"fix the suite".as_slice().into() };
    let escalate = EscalateAct {
        more: Box::default(),
        question: b"What should change?".as_slice().into(),
        context: Box::default(),
        choices: Box::new([b"Fix it".as_slice().into(), b"Leave it".as_slice().into()]),
        noun: b"tests".as_slice().into(),
        phrase: Box::default(),
        repair: None,
        because: Because::Decision,
    };
    let claimed = Finding { kind: FindingKind::Qa, ..blamed_red(1, FindingState::Claimed) };
    for act in [Triage::Route(90), Triage::Backlog, Triage::Repair(repair), Triage::Escalate(escalate)] {
        assert_eq!(triaged(claimed.clone(), act), Err(words("finding 1/1 is claimed: its proof decides it")));
    }
    let dropped = triaged(claimed, Triage::Drop(b"duplicate".as_slice().into())).expect("a drop is still taken");
    assert_eq!((dropped.state, dropped.reason.as_deref()), (FindingState::Dropped, Some(b"duplicate".as_slice())));
    let red = blamed_red(1, FindingState::Claimed);
    let blame = Triage::Blame(BlameAct { landing: None, why: b"not that landing".as_slice().into() });
    let blamed = triaged(red, blame).expect("a blame is still taken");
    assert_eq!(blamed.state, FindingState::Claimed);
    let moved = blamed.blame.expect("the blame stays").moved.expect("the move is recorded");
    assert_eq!(moved.why.as_ref(), b"not that landing");
}

#[test]
fn a_claimed_finding_refuses_a_hand_to_another_area() {
    let mut d = domain();
    d.keep_finding_row(&LIMITS, Finding { kind: FindingKind::Qa, ..blamed_red(1, FindingState::Claimed) });
    let hand =
        HandFinding { project: 1, number: 1, area: b"tests".as_slice().into(), why: b"the suite".as_slice().into() };
    let Err(refusal) = d.prepare_hand_finding(Filer::Party(7), hand) else { panic!("a claimed finding is not handed") };
    assert_eq!(refusal, words("finding 1/1 is claimed: its proof decides it"));
}
