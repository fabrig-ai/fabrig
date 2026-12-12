//! A tier's enumerated verdict is one opportunity for each flake whose ids it lists
//! (temper/docs/design/domain/finding-proofs.md, 10).
use super::{Box, Domain, Env, Limits, List, Queue, Request, TierRow, p};
use crate::findings::{Finding, FindingKind, FindingSignature, FindingState, FindingWrite};

#[derive(Hash, Debug)]
pub(super) struct Candidate {
    number: u32,
    pub(super) ids: Box<[p::TestId]>,
}

#[derive(Hash, Debug)]
pub(super) struct Opportunity {
    number: u32,
    failed: bool,
}

fn signature(finding: &Finding, run: u64) -> Option<&FindingSignature> {
    if finding.kind != FindingKind::Flake || finding.state == FindingState::Dropped || finding.closed() {
        return None;
    }
    let rate = finding.rate?;
    if rate.frozen || rate.opportunities == u32::MAX {
        return None;
    }
    let signature = finding.signature.as_ref()?;
    if signature.many || signature.ids.is_empty() {
        return None;
    }
    // The title identifies the filing run and distinguishes tiers from checks of the same name.
    let filed = crate::tiers::filing::flake_run(&finding.title, signature)?;
    if filed < run { Some(signature) } else { None }
}

pub(super) fn candidates(d: &Domain, row: &TierRow, project: u32, run: u64) -> Box<[Candidate]> {
    let mut flakes = List::uncapped();
    if row.whole_run.is_some()
        && let Some((_, tier)) = crate::tiers::setting(d, row.repository, &row.tier)
        && tier.format == p::Format::Junit
    {
        for (_, finding) in d.findings(project) {
            if let Some(signature) = signature(finding, run)
                && signature.repository == row.repository
                && signature.source == row.tier
            {
                flakes
                    .push(Candidate { number: finding.number, ids: signature.ids.clone() })
                    .expect("admitted findings");
            }
        }
    }
    flakes.into_boxed()
}

pub(super) fn opportunities(candidates: Box<[Candidate]>, mut tests: &[p::TestObservation]) -> Box<[Opportunity]> {
    let mut rates = List::with_capacity(u32::try_from(candidates.len()).expect("admitted findings"));
    for candidate in candidates {
        let (listed, rest) = tests.split_at_checked(candidate.ids.len()).expect("observations for every requested id");
        tests = rest;
        if !listed.contains(&p::TestObservation::NotListed) && !listed.contains(&p::TestObservation::Skipped) {
            rates
                .push(Opportunity { number: candidate.number, failed: listed.contains(&p::TestObservation::Failed) })
                .expect("one opportunity per flake");
        }
    }
    rates.into_boxed()
}

pub(super) fn judged(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &TierRow,
    project: u32,
    verdict: &p::Verdict,
    rates: Box<[Opportunity]>,
    out: &mut Queue<Request>,
) {
    let p::Failures::Tests(failures) = &verdict.failing else { return };
    for opportunity in rates {
        let Some(finding) = d.finding(project, opportunity.number) else { continue };
        let Some(signature) = signature(finding, verdict.number) else { continue };
        if signature.repository != row.repository || signature.source != row.tier {
            continue;
        }
        let mut failed = opportunity.failed;
        for id in &signature.ids {
            failed |= failures.contains(id) || verdict.flakes.contains(id);
        }
        let mut finding = finding.clone();
        let rate = finding.rate.as_mut().expect("qualifying flake has a rate");
        if rate.count_opportunity(failed) {
            // Commit with the tier sequence and verdict, never on a report read or rerun.
            d.commit_finding(&env.limits, FindingWrite { row: finding, erase: None }, out);
        }
    }
}
