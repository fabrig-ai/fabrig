//! A qualifying tier verdict judges the current integrated claim (temper/docs/design/domain/finding-proofs.md, 8).
use super::{Box, Commit, Domain, Env, Limits, List, Map, Queue, Read, Repository, Request, TierRow, Token, api, p};
use crate::findings::claims::{CLAIM_SOURCES, send_back};
use crate::{
    Finding, FindingClaim, FindingProof, FindingProved, FindingState, FindingWrite, MissedSource, ProofEvidence,
    ProvedRun,
};
use skein_lib::{Decimal, bytes};

#[derive(Hash, Debug)]
pub(super) struct Search {
    project: u32,
    candidates: Box<[Candidate]>,
    compared: Map<Commit, bool>,
    pending: Option<Pending>,
    decisions: Option<Box<[Decision]>>,
}

#[derive(Hash, Debug)]
struct Candidate {
    number: u32,
    claim: u32,
    compare: Option<Commit>,
    test: Option<p::TestId>, // None: red, judged by the verdict's failures alone.
}

#[derive(Clone, Copy, Hash, Debug)]
enum Pending {
    Compare { before: Commit, after: Commit },
    Artifact,
}

#[derive(Hash, Debug)]
struct Decision {
    finding: u32,
    claim: u32,
    outcome: Outcome,
}

#[derive(Clone, Copy, Hash, Debug)]
enum Outcome {
    Test(TestOutcome),
    Red,
}

#[derive(Clone, Copy, Hash, Debug)]
enum TestOutcome {
    Passed,
    Failed,
    Missed,
}

fn integrated(finding: &Finding) -> Option<&FindingClaim> {
    if finding.state != FindingState::Claimed || finding.closed() {
        return None;
    }
    let claim = finding.claim.as_ref()?;
    claim.integrated?;
    Some(claim)
}

fn waiting(claim: &FindingClaim, source: &[u8]) -> bool {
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

fn compare_needed(d: &Domain, row: &TierRow, claim: &FindingClaim, tip: Commit) -> Result<Option<Commit>, ()> {
    let commit = claim.integrated.expect("integrated claim").commit;
    if tip == commit {
        return Ok(None);
    }
    if claim.repository == row.repository
        && let Some(log) = d.landing_log(row.repository)
    {
        let mut start = None;
        let mut end = None;
        for (index, landing) in log.landings.iter().enumerate() {
            if landing.branch != claim.branch {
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

fn candidates(d: &Domain, row: &TierRow, verdict: &p::Verdict, project: u32) -> Box<[Candidate]> {
    let Some((_, tier)) = super::setting(d, row.repository, &row.tier) else { return Box::new([]) };
    let mut candidates = List::uncapped();
    let p::Failures::Tests(failed) = &verdict.failing else { return candidates.into_boxed() };
    for (_, finding) in d.findings(project) {
        let Some(claim) = integrated(finding) else { continue };
        let test = match finding.proof() {
            FindingProof::Test => {
                let Some(test) = &claim.test else { continue };
                if tier.format != p::Format::Junit
                    || row.whole_run.is_none()
                    || test.repository != row.repository
                    || !waiting(claim, &row.tier)
                {
                    continue;
                }
                Some(test.id.clone())
            }
            FindingProof::Runs => {
                let Some(signature) = &finding.signature else { continue };
                if row.goal.is_some()
                    || !finding.uncleared_red()
                    || signature.repository != row.repository
                    || signature.source != row.tier
                    || failed.is_empty()
                    || (!signature.many && !intersects(&signature.ids, failed))
                {
                    continue;
                }
                None
            }
            FindingProof::Person => continue,
        };
        let Ok(compare) = compare_needed(d, row, claim, verdict.tip) else { continue };
        candidates
            .push(Candidate { number: finding.number, claim: claim.number, compare, test })
            .expect("admitted findings");
    }
    candidates.into_boxed()
}

fn intersects(ids: &[p::TestId], failed: &[p::TestId]) -> bool {
    for id in ids {
        if failed.contains(id) {
            return true;
        }
    }
    false
}

fn current(d: &Domain, project: u32, number: u32, claim: u32) -> Option<&Finding> {
    let finding = d.finding(project, number)?;
    if integrated(finding)?.number == claim { Some(finding) } else { None }
}

/// Fetch only what the verdict can use. None of these reads commits a finding.
pub(super) fn ready(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &TierRow,
    verdict: &p::Verdict,
    out: &mut Queue<Request>,
) -> bool {
    if verdict.failing == p::Failures::Many {
        return true;
    }
    let key = (row.repository, row.tier.clone());
    let mut search = match d.tier_ops.proofs.remove(&key) {
        Some(search) => search,
        None => {
            if super::reading(d, &key) {
                return false;
            }
            let project = d.repositories.get(&row.repository).expect("adopted tier").project;
            let candidates = candidates(d, row, verdict, project);
            if candidates.is_empty() {
                return true;
            }
            Search { project, candidates, compared: Map::uncapped(), pending: None, decisions: None }
        }
    };
    if search.pending.is_some() || search.decisions.is_some() {
        let ready = search.decisions.is_some();
        keep(d, key, search);
        return ready;
    }
    if let Some(before) = next_comparison(d, &search) {
        let after = verdict.tip;
        search.pending = Some(Pending::Compare { before, after });
        keep(d, key.clone(), search);
        ask(d, env, key, api::Read::Compare { before, after }, out);
        return false;
    }
    let mut qualifying = List::with_capacity(u32::try_from(search.candidates.len()).expect("admitted findings"));
    let mut tests = false;
    for candidate in search.candidates {
        if let Some(commit) = candidate.compare
            && search.compared.get(&commit) != Some(&true)
        {
            continue;
        }
        if current(d, search.project, candidate.number, candidate.claim).is_some() {
            tests |= candidate.test.is_some();
            qualifying.push(candidate).expect("qualifying subset");
        }
    }
    search.candidates = qualifying.into_boxed();
    if tests
        && let Some(id) = row.whole_run
        && let Some((_, tier)) = super::setting(d, row.repository, &row.tier)
    {
        search.pending = Some(Pending::Artifact);
        let read = super::parts::enumeration_read(id, tier.artifact.clone(), env);
        keep(d, key.clone(), search);
        ask(d, env, key, read, out);
        return false;
    }
    search.decisions = Some(decisions(search.candidates, None));
    search.candidates = Box::new([]);
    keep(d, key, search);
    true
}

fn next_comparison(d: &Domain, search: &Search) -> Option<Commit> {
    for candidate in &search.candidates {
        if let Some(commit) = candidate.compare
            && !search.compared.contains_key(&commit)
            && current(d, search.project, candidate.number, candidate.claim).is_some()
        {
            return Some(commit);
        }
    }
    None
}

fn keep(d: &mut Domain, key: (Repository, Box<[u8]>), search: Search) {
    d.tier_ops.proofs.insert(key, search).expect("one proof read chain per tier");
}

fn ask(d: &mut Domain, env: &Env<Limits>, key: (Repository, Box<[u8]>), read: api::Read, out: &mut Queue<Request>) {
    assert!(!super::reading(d, &key), "proof reads before verdict log reads");
    d.sequence = d.sequence.checked_add(1).expect("tier proof read sequence");
    let owner = Token::new(d.sequence | (1_u64 << 59));
    let repository = key.0;
    d.tier_ops.reads.insert(owner, Read { tier: key, baseline: false, job_state: false }).expect("one read per tier");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(super) fn pending(d: &Domain, key: &(Repository, Box<[u8]>)) -> bool {
    if let Some(search) = d.tier_ops.proofs.get(key) { search.pending.is_some() } else { false }
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (Repository, Box<[u8]>),
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let mut search = d.tier_ops.proofs.remove(&key).expect("pending claim proof read");
    if d.stopping {
        return;
    }
    match search.pending.take().expect("pending proof read") {
        Pending::Compare { before, after } => {
            let holds = if let Ok(api::Answer::Compare { before: b, after: a, behind, .. }) = answer {
                b == before && a == after && behind == 0
            } else {
                false
            };
            search.compared.insert(before, holds).expect("one comparison per integration");
        }
        Pending::Artifact => {
            let candidates = core::mem::replace(&mut search.candidates, Box::new([]));
            let enumeration = match answer {
                Ok(api::Answer::File { bytes, truncated, .. }) => {
                    let mut tests = List::with_capacity(u32::try_from(candidates.len()).expect("admitted findings"));
                    for candidate in &candidates {
                        if let Some(test) = &candidate.test {
                            tests.push(test.clone()).expect("at most one test per claim");
                        }
                    }
                    p::enumerate(p::Format::Junit, &bytes, truncated, tests.into_boxed())
                }
                Ok(_) | Err(_) => None,
            };
            search.decisions = Some(decisions(candidates, enumeration));
        }
    }
    if let Some(row) = d.tiers.get(&key)
        && let Some(task) = row.task
    {
        super::wait::advanced(d, task, env.wall);
        out.push(Request::WakeProcedure { task });
    }
    keep(d, key, search);
}

fn decisions(candidates: Box<[Candidate]>, enumeration: Option<p::Enumeration>) -> Box<[Decision]> {
    let mut decisions = List::with_capacity(u32::try_from(candidates.len()).expect("admitted findings"));
    let mut at = 0_usize;
    for candidate in candidates {
        let outcome = match (&candidate.test, &enumeration) {
            (None, _) => Outcome::Red,
            (Some(_), None) => continue,
            (Some(_), Some(enumeration)) => {
                let observed = enumeration.tests.get(at).expect("one observation per requested test");
                at = at.checked_add(1).expect("bounded observations");
                Outcome::Test(match observed {
                    p::TestObservation::Passed => TestOutcome::Passed,
                    p::TestObservation::Failed => TestOutcome::Failed,
                    p::TestObservation::NotListed if enumeration.complete => TestOutcome::Missed,
                    p::TestObservation::NotListed => continue,
                })
            }
        };
        decisions
            .push(Decision { finding: candidate.number, claim: candidate.claim, outcome })
            .expect("one decision per claim");
    }
    decisions.into_boxed()
}

/// Called in the verdict's decision, after its clearing and any repair judgement.
pub(super) fn judged(d: &mut Domain, env: &Env<Limits>, row: &TierRow, verdict: &p::Verdict, out: &mut Queue<Request>) {
    let Some(search) = d.tier_ops.proofs.remove(&(row.repository, row.tier.clone())) else { return };
    let p::Failures::Tests(failed) = &verdict.failing else { return };
    let run = Decimal::of(verdict.number);
    for decision in search.decisions.expect("proof reads completed before the verdict") {
        let Some(finding) = current(d, search.project, decision.finding, decision.claim) else { continue };
        match decision.outcome {
            Outcome::Red => red(d, env, row, finding.clone(), failed, &run, out),
            Outcome::Test(observed) => {
                let claim = finding.claim.as_ref().expect("current claim");
                if !waiting(claim, &row.tier) {
                    continue;
                }
                let test = &claim.test.as_ref().expect("test claim").id;
                match observed {
                    TestOutcome::Passed if !failed.contains(test) => {
                        let mut finding = finding.clone();
                        finding.proved = Some(FindingProved {
                            claim: decision.claim,
                            at: env.wall,
                            evidence: ProofEvidence::Run(ProvedRun {
                                source: row.tier.clone(),
                                run: verdict.number,
                                test: test.clone(),
                            }),
                        });
                        d.commit_finding(&env.limits, FindingWrite { row: finding, erase: None }, out);
                    }
                    TestOutcome::Passed | TestOutcome::Failed => {
                        let why = test_words(test, b" failed in ", &row.tier, &run);
                        send_back(d, &env.limits, finding.clone(), why, out);
                    }
                    TestOutcome::Missed => {
                        let why = test_words(test, b" is not in ", &row.tier, &run);
                        miss(d, env, finding.clone(), &row.tier, Some(verdict.number), why, out);
                    }
                }
            }
        }
    }
}

fn test_words(test: &[u8], reason: &[u8], tier: &[u8], run: &Decimal) -> Box<[u8]> {
    let tail = bytes::concat(&[reason, tier, b" run ", run.as_bytes()]);
    let prefix = b"its test ";
    let room = 200_usize.saturating_sub(prefix.len()).saturating_sub(tail.len());
    bytes::concat(&[prefix, &crate::text::fit(test, room, b"..."), &tail])
}

fn red(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &TierRow,
    finding: Finding,
    failed: &[p::TestId],
    run: &Decimal,
    out: &mut Queue<Request>,
) {
    let Some(signature) = &finding.signature else { return };
    let mut count = 0_u64;
    for id in &signature.ids {
        if failed.contains(id) {
            count = count.checked_add(1).expect("bounded red signature");
        }
    }
    if count == 0 {
        return;
    }
    let claim = finding.claim.as_ref().expect("current red claim");
    let why = bytes::concat(&[
        &row.tier,
        b" run ",
        run.as_bytes(),
        b" still fails ",
        Decimal::of(count).as_bytes(),
        b" of its tests after its claim #",
        Decimal::of(u64::from(claim.number)).as_bytes(),
    ]);
    send_back(d, &env.limits, finding, why, out);
}

fn miss(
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

pub(super) fn gone(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut gone = List::uncapped();
    for ((repository, source), _) in &d.tiers {
        if super::setting(d, *repository, source).is_none()
            && let Some(adopted) = d.repositories.get(repository)
        {
            gone.push((adopted.project, *repository, source.clone())).expect("retired tiers");
        }
    }
    for (project, repository, source) in gone.into_boxed() {
        // A source still named by a JUnit gate is for that gate to judge.
        if gate_lists_tests(d, project, repository, &source) {
            continue;
        }
        let mut waiting_rows = List::uncapped();
        for (_, finding) in d.findings(project) {
            let Some(claim) = integrated(finding) else { continue };
            if let Some(test) = &claim.test
                && test.repository == repository
                && waiting(claim, &source)
            {
                waiting_rows.push(finding.clone()).expect("admitted findings");
            }
        }
        for finding in waiting_rows.into_boxed() {
            let why = bytes::concat(&[b"its tier ", &source, b" is gone"]);
            miss(d, env, finding, &source, None, why, out);
        }
    }
}

fn gate_lists_tests(d: &Domain, project: u32, repository: Repository, source: &[u8]) -> bool {
    let Some(checks) = d.repository_gates(project, repository) else { return false };
    for gate in &checks.gates {
        if gate.name.as_ref() == source
            && let Some(report) = &gate.report
            && report.format == p::Format::Junit
        {
            return true;
        }
    }
    false
}
