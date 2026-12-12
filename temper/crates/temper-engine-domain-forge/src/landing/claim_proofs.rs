//! A gate's run can prove a finding independently of the round's receipts
//! (temper/docs/design/domain/landing-proof.md, 2.2; temper/docs/design/domain/finding-proofs.md, 8).
use super::{Check, Domain, Env, Limits, ReceiptKey, Request, api, dispatched_base};
use crate::findings::run_proofs::{self, TestOutcome, compare_needed, current, integrated, waiting};
use alloc::boxed::Box;
use skein_forge_client::Event;
use skein_lib::{List, Map, Queue, Token};
use temper_engine_domain_forge_tiers::{Format, enumerate_for_proof};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Source {
    project: u32,
    repository: api::Repository,
    name: Box<[u8]>,
}

#[derive(Hash, Debug)]
pub(crate) struct State {
    searches: Map<Source, Search>,
    reads: Map<Token, Source>,
}

#[derive(Hash, Debug)]
struct Search {
    current: Option<Proof>,
    queued: Queue<Proof>,
    pending: Option<Reading>,
}

#[derive(Clone, Copy, Hash, Debug)]
enum Reading {
    Compare(api::Commit),
    Artifact,
}

#[derive(Clone, Hash, Debug)]
pub(super) struct Proof {
    source: Source,
    base: api::Commit,
    number: u64,
    candidates: Box<[Candidate]>,
    artifact: Option<Artifact>,
}

#[derive(Clone, Hash, Debug)]
struct Artifact {
    run: u64,
    name: Box<[u8]>,
}

#[derive(Clone, Hash, Debug)]
struct Candidate {
    finding: u32,
    claim: u32,
    test: Box<[u8]>,
    base: Base,
    outcome: Option<TestOutcome>,
}

#[derive(Clone, Copy, Hash, Debug)]
enum Base {
    Holds,
    Compare(api::Commit),
    Missing,
}

impl State {
    pub(super) fn new() -> Self {
        Self { searches: Map::uncapped(), reads: Map::uncapped() }
    }

    pub(crate) fn reading(&self, owner: Token) -> bool {
        self.reads.contains_key(&owner)
    }
}

impl Proof {
    fn capture(d: &Domain, key: &ReceiptKey, run: &api::Run) -> Option<Self> {
        let name = match &key.check {
            Check::Gate(name) => name,
            Check::Tier(_) => return None,
        };
        let flight = d.landing.flights.get(key)?;
        let row = d.landing.rows.get(&flight.task)?;
        let base = dispatched_base(row, flight)?;
        let mut candidates = List::uncapped();
        for (_, finding) in d.findings(key.project) {
            if finding.proof() != crate::FindingProof::Test {
                continue;
            }
            let Some(claim) = integrated(finding) else { continue };
            let Some(test) = &claim.test else { continue };
            if test.repository != key.repository || !waiting(claim, name) {
                continue;
            }
            let base = match compare_needed(d, key.repository, &row.landing.branch, claim, base) {
                Ok(None) => Base::Holds,
                Ok(Some(commit)) => Base::Compare(commit),
                Err(()) => continue,
            };
            candidates
                .push(Candidate {
                    finding: finding.number,
                    claim: claim.number,
                    test: test.id.clone(),
                    base,
                    outcome: None,
                })
                .expect("admitted findings");
        }
        if candidates.is_empty() {
            return None;
        }
        let source = Source { project: key.project, repository: key.repository, name: name.clone() };
        Some(Self { source, base, number: run.number, candidates: candidates.into_boxed(), artifact: None })
    }

    fn observe(&mut self, answer: &Result<api::Answer, api::Error>) -> bool {
        let Ok(api::Answer::File { bytes, truncated, .. }) = answer else { return false };
        let mut tests = List::with_capacity(u32::try_from(self.candidates.len()).expect("admitted findings"));
        for candidate in &self.candidates {
            tests.push(candidate.test.clone()).expect("one test per claim");
        }
        let Some(enumeration) = enumerate_for_proof(Format::Junit, bytes, *truncated, tests.into_boxed()) else {
            return false;
        };
        let mut any = false;
        for (at, candidate) in self.candidates.iter_mut().enumerate() {
            candidate.outcome = TestOutcome::observed(&enumeration, at);
            any |= candidate.outcome.is_some();
        }
        any
    }

    fn read(&mut self, d: &Domain, env: &Env<Limits>) -> Option<(Reading, api::Read)> {
        let mut holds = false;
        for candidate in &self.candidates {
            if (self.artifact.is_none() && candidate.outcome.is_none()) || !candidate.waits(d, &self.source) {
                continue;
            }
            match candidate.base {
                Base::Compare(before) => {
                    return Some((Reading::Compare(before), api::Read::Compare { before, after: self.base }));
                }
                Base::Holds => holds = true,
                Base::Missing => {}
            }
        }
        if holds && let Some(artifact) = self.artifact.take() {
            let read =
                crate::tiers::parts::enumeration_read(artifact.run, artifact.name, env.limits.client.answer_bytes);
            return Some((Reading::Artifact, read));
        }
        None
    }

    fn judged(self, d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
        for candidate in self.candidates {
            let holds = match candidate.base {
                Base::Holds => true,
                Base::Compare(_) | Base::Missing => false,
            };
            if holds
                && let Some(outcome) = candidate.outcome
                && let Some(finding) = current(d, self.source.project, candidate.finding, candidate.claim)
            {
                run_proofs::judge(d, env, finding.clone(), &self.source.name, self.number, outcome, out);
            }
        }
    }
}

impl Candidate {
    fn waits(&self, d: &Domain, source: &Source) -> bool {
        let Some(finding) = current(d, source.project, self.finding, self.claim) else { return false };
        let Some(claim) = &finding.claim else { return false };
        finding.proof() == crate::FindingProof::Test && waiting(claim, &source.name)
    }
}

pub(super) fn passed(d: &Domain, key: &ReceiptKey, run: &api::Run) -> Option<Proof> {
    let report = d.flight_gate_report(key)?;
    if report.format != Format::Junit {
        return None;
    }
    let mut proof = Proof::capture(d, key, run)?;
    proof.artifact = Some(Artifact { run: run.id, name: report.artifact.clone() });
    Some(proof)
}

/// The refusal already reads its report. Keep only the waiting tests' observations,
/// and offer them only if this run goes on to be judged.
pub(super) fn failed(
    d: &Domain,
    key: &ReceiptKey,
    run: &api::Run,
    answer: &Result<api::Answer, api::Error>,
) -> Option<Proof> {
    let mut proof = Proof::capture(d, key, run)?;
    if proof.observe(answer) { Some(proof) } else { None }
}

pub(super) fn submit(d: &mut Domain, proof: Option<Proof>) {
    let Some(proof) = proof else { return };
    let work = &mut d.landing.claim_proofs.searches;
    if let Some(search) = work.get_mut(&proof.source) {
        search.queued.push(proof);
    } else {
        work.insert(proof.source.clone(), Search { current: Some(proof), queued: Queue::uncapped(), pending: None })
            .expect("one queue per source");
    }
}

/// Work is taken after the foreground client outputs. A source's subsequent
/// runs cannot judge its claims ahead of an earlier verdict still reading.
pub(crate) fn next(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) -> Option<Event> {
    if d.stopping {
        return None;
    }
    let mut ready = List::with_capacity(d.landing.claim_proofs.searches.len());
    for (source, search) in &d.landing.claim_proofs.searches {
        if search.pending.is_none() {
            ready.push(source.clone()).expect("one search per source");
        }
    }
    for source in ready.into_boxed() {
        let mut search = d.landing.claim_proofs.searches.remove(&source).expect("ready source");
        for _ in 0..search.queued.len().saturating_add(1) {
            let proof = match search.current.take() {
                Some(proof) => Some(proof),
                None => search.queued.pop(),
            };
            let Some(mut proof) = proof else { break };
            if let Some((kind, read)) = proof.read(d, env) {
                search.current = Some(proof);
                search.pending = Some(kind);
                d.sequence = d.sequence.checked_add(1).expect("gate proof read sequence");
                let owner = Token::new(d.sequence | (1_u64 << 62));
                let repository = source.repository;
                let state = &mut d.landing.claim_proofs;
                state.searches.insert(source.clone(), search).expect("one queue per source");
                state.reads.insert(owner, source).expect("one read per source");
                return Some(Event::Read { owner, repository, read });
            }
            proof.judged(d, env, out);
        }
    }
    None
}

pub(crate) fn answered(d: &mut Domain, owner: Token, answer: &Result<api::Answer, api::Error>) {
    let state = &mut d.landing.claim_proofs;
    let source = state.reads.remove(&owner).expect("gate proof read");
    let search = state.searches.get_mut(&source).expect("gate proof search");
    let proof = search.current.as_mut().expect("reading gate proof");
    match search.pending.take().expect("pending gate proof read") {
        Reading::Compare(before) => {
            let holds = run_proofs::comparison_holds(answer, before, proof.base);
            for candidate in &mut proof.candidates {
                match candidate.base {
                    Base::Compare(commit) if commit == before => {
                        candidate.base = if holds { Base::Holds } else { Base::Missing };
                    }
                    Base::Compare(_) | Base::Holds | Base::Missing => {}
                }
            }
        }
        Reading::Artifact => {
            if !proof.observe(answer) {
                search.current = None;
            }
        }
    }
}
