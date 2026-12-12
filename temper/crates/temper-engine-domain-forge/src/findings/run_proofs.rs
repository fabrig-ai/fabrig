//! Judgement shared by tiers and gates (temper/docs/design/domain/finding-proofs.md, 8).
use super::claims::{CLAIM_SOURCES, send_back};
use crate::{
    Domain, Finding, FindingClaim, FindingProof, FindingProved, FindingState, FindingWrite, Limits, MissedSource,
    ProofEvidence, ProvedRun, Request,
};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Repository};
use skein_lib::{Decimal, Env, List, Queue, bytes};
use temper_engine_domain_forge_tiers::{Enumeration, TestObservation};

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) enum TestOutcome {
    Passed,
    Failed,
    Missed,
}

impl TestOutcome {
    pub(crate) fn observed(enumeration: &Enumeration, at: usize) -> Option<Self> {
        match enumeration.tests.get(at).expect("one observation per requested test") {
            TestObservation::Passed => Some(Self::Passed),
            TestObservation::Failed => Some(Self::Failed),
            TestObservation::NotListed | TestObservation::Skipped if enumeration.complete => Some(Self::Missed),
            TestObservation::NotListed | TestObservation::Skipped => None,
        }
    }
}

pub(crate) fn integrated(finding: &Finding) -> Option<&FindingClaim> {
    if finding.state != FindingState::Claimed || finding.closed() {
        return None;
    }
    let claim = finding.claim.as_ref()?;
    claim.integrated?;
    Some(claim)
}

pub(crate) fn waiting(claim: &FindingClaim, source: &[u8]) -> bool {
    for missed in &claim.missed {
        if missed.source.as_ref() == source {
            return false;
        }
    }
    for name in &claim.sources {
        if name.as_ref() == source {
            return true;
        }
    }
    false
}

pub(crate) fn compare_needed(
    d: &Domain,
    repository: Repository,
    branch: &[u8],
    claim: &FindingClaim,
    tip: Commit,
) -> Result<Option<Commit>, ()> {
    let commit = claim.integrated.expect("integrated claim").commit;
    if tip == commit {
        return Ok(None);
    }
    if claim.repository == repository
        && let Some(log) = d.landing_log(repository)
    {
        let mut start = None;
        let mut end = None;
        for (index, landing) in log.landings.iter().enumerate() {
            if landing.branch.as_ref() != branch {
                continue;
            }
            if landing.commit == commit {
                start = Some(index);
            }
            if landing.commit == tip {
                end = Some(index);
            }
        }
        if let (Some(start), Some(end)) = (start, end) {
            return if start <= end { Ok(None) } else { Err(()) };
        }
    }
    Ok(Some(commit))
}

/// A comparison names the requested pair; zero behind means the base holds it.
pub(crate) fn comparison_holds(answer: &Result<Answer, Error>, before: Commit, after: Commit) -> bool {
    if let Ok(Answer::Compare { before: b, after: a, behind, .. }) = answer {
        *b == before && *a == after && *behind == 0
    } else {
        false
    }
}

pub(crate) fn current(d: &Domain, project: u32, number: u32, claim: u32) -> Option<&Finding> {
    let finding = d.finding(project, number)?;
    if integrated(finding)?.number == claim { Some(finding) } else { None }
}

pub(crate) fn judge(
    d: &mut Domain,
    env: &Env<Limits>,
    mut finding: Finding,
    source: &[u8],
    number: u64,
    outcome: TestOutcome,
    out: &mut Queue<Request>,
) {
    if finding.proof() != FindingProof::Test {
        return;
    }
    let Some(claim) = integrated(&finding) else { return };
    let Some(test) = &claim.test else { return };
    if !waiting(claim, source) {
        return;
    }
    match outcome {
        TestOutcome::Passed => {
            finding.proved = Some(FindingProved {
                claim: claim.number,
                at: env.wall,
                evidence: ProofEvidence::Run(ProvedRun { source: source.into(), run: number, test: test.id.clone() }),
            });
            d.commit_finding(&env.limits, FindingWrite { row: finding, erase: None }, out);
        }
        TestOutcome::Failed => {
            let why = test_words(&test.id, b" failed in ", source, &Decimal::of(number));
            send_back(d, &env.limits, finding, why, out);
        }
        TestOutcome::Missed => {
            let why = test_words(&test.id, b" is not in ", source, &Decimal::of(number));
            miss(d, env, finding, source, Some(number), why, out);
        }
    }
}

fn test_words(test: &[u8], reason: &[u8], source: &[u8], run: &Decimal) -> Box<[u8]> {
    let tail = bytes::concat(&[reason, source, b" run ", run.as_bytes()]);
    let prefix = b"its test ";
    let room = 200_usize.saturating_sub(prefix.len()).saturating_sub(tail.len());
    bytes::concat(&[prefix, &crate::text::fit(test, room, b"..."), &tail])
}

pub(crate) fn miss(
    d: &mut Domain,
    env: &Env<Limits>,
    mut finding: Finding,
    source: &[u8],
    run: Option<u64>,
    why: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let claim = finding.claim.as_mut().expect("missing source's claim");
    if !waiting(claim, source) {
        return;
    }
    let mut missed = List::from_boxed(core::mem::replace(&mut claim.missed, Box::new([])));
    missed.raise(CLAIM_SOURCES);
    missed.push(MissedSource { source: source.into(), run }).expect("at most one miss per source");
    claim.missed = missed.into_boxed();
    for remaining in &claim.sources {
        if waiting(claim, remaining) {
            d.commit_finding(&env.limits, FindingWrite { row: finding, erase: None }, out);
            return;
        }
    }
    send_back(d, &env.limits, finding, why, out);
}
