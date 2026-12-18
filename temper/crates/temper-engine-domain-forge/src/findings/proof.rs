//! Choosing a proof and protecting an integrated claim (temper/docs/design/domain/finding-proofs.md, 2 and 7).
use super::{
    Finding, FindingKind, FindingProof, FindingRefusal, FindingState, ProofAct, ProofChoice, Triage, escalating,
};
use alloc::boxed::Box;
use skein_lib::bytes;

pub fn check_unclaimed(row: &Finding) -> Result<(), FindingRefusal> {
    if row.state == FindingState::Claimed {
        return Err(escalating::refuse(row, &[b" is claimed: its proof decides it"]));
    }
    Ok(())
}

/// Refuse triage blocked by proof before checking an act's targets.
pub fn check_triage_proof(row: &Finding, act: &Triage) -> Result<(), FindingRefusal> {
    match act {
        Triage::Proof(_) if row.state == FindingState::Claimed || row.closed() => {
            Err(escalating::refuse(row, &[b" is claimed: its proof is under way"]))
        }
        Triage::Route(_) | Triage::Backlog | Triage::Repair(_) | Triage::Escalate(_) => check_unclaimed(row),
        Triage::Proof(_) | Triage::Drop(_) | Triage::Blame(_) => Ok(()),
    }
}

#[must_use]
pub fn proof_why_fits(why: &[u8]) -> bool {
    crate::settings::words_fit(why, 200)
        && bytes::find(why, b"\xe2\x80\xa8").is_none()
        && bytes::find(why, b"\xe2\x80\xa9").is_none()
}

pub(super) fn filing(
    kind: FindingKind,
    proof: Option<FindingProof>,
    why: Option<Box<[u8]>>,
) -> Result<ProofChoice, FindingRefusal> {
    let default = FindingProof::default_for(kind);
    let proof = proof.unwrap_or(default);
    check_kind(kind, proof)?;
    if let Some(why) = &why
        && !proof_why_fits(why)
    {
        return Err(FindingRefusal::Words(b"proof_why: one line of 1 to 200 UTF-8 bytes".as_slice().into()));
    }
    if proof == default {
        return Ok(ProofChoice { proof, why: None });
    }
    if why.is_none() && false {
        return Err(FindingRefusal::Words(bytes::concat(&[
            b"a proof other than ",
            kind_word(kind),
            b"'s default takes a why",
        ])));
    }
    Ok(ProofChoice { proof, why })
}

pub(super) fn change(row: &mut Finding, act: ProofAct) -> Result<(), FindingRefusal> {
    check_kind(row.kind, act.proof)?;
    if !proof_why_fits(&act.why) {
        return Err(FindingRefusal::Words(b"why".as_slice().into()));
    }
    row.proof = Some(ProofChoice { proof: act.proof, why: Some(act.why) });
    Ok(())
}

fn check_kind(kind: FindingKind, proof: FindingProof) -> Result<(), FindingRefusal> {
    let allowed: &[u8] = match kind {
        FindingKind::Red | FindingKind::Flake if proof == FindingProof::Runs => return Ok(()),
        FindingKind::Red | FindingKind::Flake => b"runs",
        FindingKind::Qa | FindingKind::Review | FindingKind::Feedback if proof != FindingProof::Runs => return Ok(()),
        FindingKind::Qa | FindingKind::Review => b"test or person",
        FindingKind::Feedback => b"person or test",
    };
    Err(FindingRefusal::Words(bytes::concat(&[b"a ", kind_word(kind), b" finding is proved by ", allowed])))
}

fn kind_word(kind: FindingKind) -> &'static [u8] {
    match kind {
        FindingKind::Qa => b"qa",
        FindingKind::Flake => b"flake",
        FindingKind::Red => b"red",
        FindingKind::Review => b"review",
        FindingKind::Feedback => b"feedback",
    }
}
