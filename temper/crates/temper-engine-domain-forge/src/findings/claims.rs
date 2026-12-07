//! Claims at landings and their integration (temper/docs/design/domain/finding-proofs.md, 5–8).
use crate::{
    ChangeRow, ClaimIntegration, Domain, Finding, FindingClaim, FindingKind, FindingProof, FindingState, FindingWrite,
    FlakeTrials, Limits, Request,
};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, Env, List, Queue, bytes};
use temper_engine_domain_forge_tiers::Format;

const CLAIM_COMMITS: u32 = 4;
pub(crate) const CLAIM_SOURCES: u32 = 32;

/// Record the claim changes in the first decision that keeps this merge.
pub(crate) fn landed(
    d: &mut Domain,
    env: &Env<Limits>,
    change: &ChangeRow,
    destination: &[u8],
    head: Option<Commit>,
    merge: Commit,
    out: &mut Queue<Request>,
) {
    let Some(repository) = d.repository(change.repository) else { return };
    let project = repository.project;
    let into_base = destination == repository.landing.as_ref();
    let mut affected = List::uncapped();
    for (_, finding) in d.findings(project) {
        if finding.state == FindingState::Dropped || finding.closed() {
            continue;
        }
        if claim_for(change, finding.number).is_some() || carried(change, finding) || reverted(change, finding) {
            affected.push(finding.number).expect("affected findings");
        }
    }
    for number in affected.into_boxed() {
        let mut finding = d.finding(project, number).expect("affected finding").clone();
        let mut back = None;
        if reverted(change, &finding) {
            forget_claim(&mut finding);
            if finding.state == FindingState::Claimed {
                back = Some(revert_words(change));
                finding.state = FindingState::New;
            }
        }
        let moved = if let Some(claim) = claim_for(change, number) {
            forget_claim(&mut finding);
            finding.claims = finding.claims.checked_add(1).expect("finding claim number room");
            // Some readbacks identify the merge without its original head.
            let commits: Box<[Commit]> = match head {
                Some(head) => Box::new([head, merge]),
                None => Box::new([merge]),
            };
            finding.claim = Some(FindingClaim {
                number: finding.claims,
                change: change.task,
                pull: change.pull,
                repository: change.repository,
                branch: destination.into(),
                commits,
                test: if finding.proof() == FindingProof::Test { claim.test.clone() } else { None },
                integrated: None,
                sources: Box::default(),
                missed: Box::default(),
            });
            true
        } else if carried(change, &finding) {
            let claim = finding.claim.as_mut().expect("carried claim");
            claim.branch = destination.into();
            if claim.commits.len() < skein_lib::usize_of(CLAIM_COMMITS) {
                let mut commits = List::from_boxed(core::mem::replace(&mut claim.commits, Box::new([])));
                commits.raise(CLAIM_COMMITS);
                commits.push(merge).expect("claim commit room checked");
                claim.commits = commits.into_boxed();
            }
            true
        } else {
            false
        };
        if moved && into_base {
            finding.claim.as_mut().expect("integrated claim").integrated =
                Some(ClaimIntegration { commit: merge, at: env.wall });
            finding.state = FindingState::Claimed;
            match start_proof(d, &mut finding) {
                Ok(()) => back = None,
                Err(why) => back = Some(why),
            }
        }
        if let Some(why) = back {
            send_back(d, &env.limits, finding, why, out);
        } else {
            let proof_by_person = moved && into_base && finding.proof() == FindingProof::Person;
            let claim = finding.claims;
            d.commit_finding(&env.limits, FindingWrite { row: finding, erase: None }, out);
            if proof_by_person {
                out.push(Request::AskFinding { project, number, claim });
            }
        }
    }
    if let Some(goal) = d.goal_branch_holder(&crate::branch_name(change.repository, destination)) {
        super::acceptance::landing(d, project, goal, out);
    }
}

#[expect(clippy::manual_find, reason = "step code seeks a matching claim without closures")]
fn claim_for(change: &ChangeRow, number: u32) -> Option<&crate::ChangeClaim> {
    for claim in &change.claims {
        if claim.finding == number {
            return Some(claim);
        }
    }
    None
}

fn carried(change: &ChangeRow, finding: &Finding) -> bool {
    let Some(claim) = &finding.claim else { return false };
    // A prepared landing names the held source separately. A held-branch
    // landing uses that branch as the pull's own head branch.
    let source = change.source.as_deref().unwrap_or(&change.branch);
    claim.integrated.is_none() && claim.repository == change.repository && source == claim.branch.as_ref()
}

fn reverted(change: &ChangeRow, finding: &Finding) -> bool {
    let Some(claim) = &finding.claim else { return false };
    for commit in &claim.commits {
        if change.reverts.contains(commit) {
            return true;
        }
    }
    false
}

fn revert_words(change: &ChangeRow) -> Box<[u8]> {
    let prefix = b"its claim was reverted by ";
    match change.pull {
        Some(pull) => bytes::concat(&[prefix, b"#", Decimal::of(pull).as_bytes()]),
        None => bytes::concat(&[prefix, b"change ", Decimal::of(change.task).as_bytes()]),
    }
}

fn forget_claim(finding: &mut Finding) {
    finding.claim = None;
    finding.ask = None;
    finding.trials = None;
}

pub(crate) fn send_back(
    d: &mut Domain,
    limits: &Limits,
    mut finding: Finding,
    why: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    returned(&mut finding, why);
    // Later members of this turn must see the new claim count before the root assigns the holding.
    super::acceptance::finding_write(d, finding.project, finding.number, Some(&finding), out);
    d.keep_finding_row(limits, finding.clone());
    out.push(Request::ReturnFinding(finding));
}

impl Domain {
    /// A failed trial ends the claim, not the failed proof's record and log.
    pub fn return_failed_trial(&mut self, limits: &Limits, mut row: Finding, why: Box<[u8]>, out: &mut Queue<Request>) {
        let trials = row.trials.take();
        returned(&mut row, why);
        row.trials = trials;
        super::acceptance::finding_write(self, row.project, row.number, Some(&row), out);
        self.keep_finding_row(limits, row.clone());
        out.push(Request::ReturnFinding(row));
    }
}

pub(super) fn returned(finding: &mut Finding, why: Box<[u8]>) {
    forget_claim(finding);
    finding.state = FindingState::New;
    finding.goal = None;
    finding.why = Some(why);
    finding.hander = None;
}

/// The integration hook: start the proof using the settings in force at the landing.
fn start_proof(d: &Domain, finding: &mut Finding) -> Result<(), Box<[u8]>> {
    match finding.proof() {
        FindingProof::Runs => {
            if finding.kind == FindingKind::Flake {
                start_flake_proof(finding);
            }
            Ok(())
        }
        FindingProof::Person => Ok(()),
        FindingProof::Test => {
            let claim = finding.claim.as_mut().expect("integrated claim");
            let Some(test) = &claim.test else { return Err(b"its claim names no test".as_slice().into()) };
            claim.sources = proof_sources(d, finding.project, test.repository);
            if !claim.sources.is_empty() {
                return Ok(());
            }
            let words = match d.repository(test.repository) {
                Some(repo) => {
                    bytes::concat(&[b"no gate or tier of ", &repo.owner, b"/", &repo.name, b" lists the tests it runs"])
                }
                None => b"its test's repository is no longer adopted".as_slice().into(),
            };
            Err(crate::text::fit(&words, 200, b"..."))
        }
    }
}

fn start_flake_proof(finding: &mut Finding) {
    let claim = finding.claim.as_ref().expect("integrated claim");
    let at = claim.integrated.expect("integration kept before its proof").at;
    if let Some(rate) = &mut finding.rate {
        rate.frozen = true;
        if let Some(count) = super::flake_trials(rate.failed, rate.opportunities) {
            finding.trials = Some(FlakeTrials {
                claim: claim.number,
                pinned: None,
                count,
                passed: 0,
                cpu_ms: 0,
                job: None,
                waited: false,
                log: None,
            });
            return;
        }
    }
    super::ask_owners(finding, at, b"its rate is unknown".as_slice().into());
}

pub(crate) fn proof_sources(d: &Domain, project: u32, repository: Repository) -> Box<[Box<[u8]>]> {
    let mut sources = List::with_capacity(CLAIM_SOURCES);
    let Some(checks) = d.repository_gates(project, repository) else { return sources.into_boxed() };
    for gate in &checks.gates {
        if let Some(report) = &gate.report
            && report.format == Format::Junit
        {
            source(&mut sources, &gate.name);
        }
    }
    for tier in &checks.tiers {
        if tier.format == Format::Junit {
            source(&mut sources, &tier.name);
        }
    }
    sources.into_boxed()
}

fn source(sources: &mut List<Box<[u8]>>, name: &[u8]) {
    if sources.len() == CLAIM_SOURCES {
        return;
    }
    for kept in sources.as_slice() {
        if kept.as_ref() == name {
            return;
        }
    }
    sources.push(name.into()).expect("claim source room checked");
}
