//! A finding's proof: the calls that file it with one or change it, and what the finding tool shows of it.
use crate::Called;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

pub use forge::{FindingKind, FindingProof};

/// The call that files a high finding of this kind, as a run does: its proof as named, or the kind's default
/// where none, and the why of a departure from it.
#[must_use]
pub fn file_call(kind: FindingKind, proof: Option<FindingProof>, why: Option<&str>) -> engine::Tool {
    engine::Tool::Finding(engine::FindingCall::File {
        kind,
        severity: forge::Severity::High,
        area: None,
        title: b"Broken test".as_slice().into(),
        body: b"Try a fresh start".as_slice().into(),
        proof,
        proof_why: why.map(|why| why.as_bytes().into()),
    })
}

/// The call that changes the proof of the finding `number`, as a run does.
#[must_use]
pub fn proof_call(number: u32, proof: FindingProof, why: &str) -> engine::Tool {
    let act = forge::Triage::Proof(forge::ProofAct { proof, why: why.as_bytes().into() });
    engine::Tool::Finding(engine::FindingCall::Triage { number, act })
}

/// The call that shows the finding `number`.
#[must_use]
pub fn show_call(number: u32) -> engine::Tool {
    engine::Tool::Finding(engine::FindingCall::Show { number })
}

/// The refusal's words where the finding call `called` wrote nothing, none where it was kept.
///
/// # Panics
/// Where the call was no finding write.
#[must_use]
pub fn finding_refusal(called: &Called) -> Option<String> {
    let engine::CallAnswer::Finding(answer) = &called.answer else { panic!("no finding answer: {called:?}") };
    let engine::FindingToolAnswer::Write(reply) = answer.as_ref() else { panic!("no finding write: {called:?}") };
    let Err(refusal) = &reply.result else { return None };
    Some(String::from_utf8_lossy(&refusal.words(reply.project, reply.number, b"")).into_owned())
}

/// The proof, and the why of it, that the finding tool's show call `called` printed.
///
/// # Panics
/// Where the call was no show of a finding.
#[must_use]
pub fn shown_proof(called: &Called) -> (FindingProof, Option<String>) {
    let engine::CallAnswer::Finding(answer) = &called.answer else { panic!("no finding answer: {called:?}") };
    let engine::FindingToolAnswer::Show { finding: Some(finding), .. } = answer.as_ref() else {
        panic!("no finding shown: {called:?}")
    };
    (finding.row.proof, finding.row.proof_why.as_deref().map(|why| String::from_utf8_lossy(why).into_owned()))
}
