//! Flake proof jobs (temper/docs/design/domain/finding-proofs.md, 11–12).
use super::{Decision, Domain, Env, Limits, forge, forge_route, tasks};
use alloc::boxed::Box;
use forge::findings::live_trials;
use jig_domain_contract::{ops, procedures};
use jig_domain_core::{ProcedureStep, StepEnd};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, Duration, List, Map, Queue, Set, Wall, bytes};
use temper_protocol_worker_wire::{self as wire, v1};

const CODE: u32 = forge::FLAKE_TRIALS_CODE;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Subject {
    project: u32,
    number: u32,
    claim: u32,
    repository: Repository,
}

/// The procedure's spec retains its initial cursor even after the landing log rolls over.
/// `waited` with this same pin means wait for a later landing; with a new pin it means retry.
#[derive(Clone, Copy, Hash, Debug)]
struct Driver {
    subject: Subject,
    initial: Commit,
    at: Wall,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Phase {
    Idle,
    Selected,
    Running(u64),
    Lost(u64),
    Draining(u64),
}

#[derive(Hash, Debug)]
pub(crate) struct Flights {
    drivers: Map<u64, Driver>,
    changed: Set<Repository>,
}

impl Default for Flights {
    fn default() -> Self {
        Self { drivers: Map::uncapped(), changed: Set::with_capacity(u32::MAX) }
    }
}

fn due(domain: &mut Domain, repository: Repository) {
    domain.flake_trials.changed.insert(repository).expect("one wake per repository");
}

pub(super) fn kept(domain: &mut Domain, record: &forge::Stored) {
    if domain.config.trial_kind.is_none() {
        return;
    }
    if let forge::Stored::LandingLog(row) = record {
        due(domain, row.repository);
    } else if let forge::Stored::Verification(row) = record {
        due(domain, row.repository);
    } else if let forge::Stored::Finding(row) = record {
        if row.trials.is_some()
            && let Some(signature) = &row.signature
        {
            due(domain, signature.repository);
        }
        // A replaced claim can leave a job to drain on a different repository.
        for (_, driver) in &domain.flake_trials.drivers {
            if (driver.subject.project, driver.subject.number) == (row.project, row.number) {
                domain.flake_trials.changed.insert(driver.subject.repository).expect("one wake per repository");
            }
        }
    }
}

pub(super) fn catch_up(domain: &mut Domain) {
    if domain.config.trial_kind.is_some() {
        for repository in &domain.forge.trial_repositories() {
            due(domain, *repository);
        }
    }
}

fn current(domain: &Domain, subject: Subject) -> Option<&forge::Finding> {
    let row = domain.forge.finding(subject.project, subject.number)?;
    let (claim, _) = live_trials(row)?;
    if claim.number == subject.claim && row.signature.as_ref()?.repository == subject.repository {
        Some(row)
    } else {
        None
    }
}

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) -> bool {
    if domain.stopping || domain.engine_settling || domain.flake_trials.changed.is_empty() {
        return false;
    }
    let mut changed = core::mem::replace(&mut domain.flake_trials.changed, Set::with_capacity(u32::MAX));
    while let Some(repository) = changed.pop_first() {
        refresh(domain, env, decision, repository);
    }
    true
}

fn refresh(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, repository: Repository) {
    let mut drivers = List::uncapped();
    for (&task, &driver) in &domain.flake_trials.drivers {
        if driver.subject.repository == repository {
            drivers.push((task, driver)).expect("one entry per trial procedure");
        }
    }
    let mut busy = false;
    for &(task, driver) in &drivers {
        match driver.phase {
            Phase::Idle => {
                if current(domain, driver.subject).is_none() {
                    wake(domain, task);
                }
            }
            Phase::Running(child) if current(domain, driver.subject).is_none() && !offered(domain, child) => {
                busy = true;
                drain(domain, task, driver.subject.project, child);
            }
            Phase::Lost(child) => {
                busy = true;
                drain(domain, task, driver.subject.project, child);
            }
            Phase::Running(_) | Phase::Selected | Phase::Draining(_) => busy = true,
        }
    }
    let Some(adopted) = domain.forge.repository(repository) else { return };
    let project = adopted.project;
    let mut rows = List::uncapped();
    for (_, row) in domain.forge.findings(project) {
        if let Some((claim, _)) = live_trials(row)
            && let Some(signature) = &row.signature
            && signature.repository == repository
        {
            rows.push((row.number, claim.number)).expect("one entry per trial finding");
        }
    }
    let mut oldest = None;
    for (number, claim) in rows.into_boxed() {
        let subject = Subject { project, number, claim, repository };
        let mut existing = None;
        for &(task, driver) in &drivers {
            if driver.subject == subject {
                existing = Some((task, driver));
                break;
            }
        }
        let Some((task, order)) = ready(domain, env, decision, subject, existing) else { continue };
        let candidate = (order, task);
        if let Some(previous) = oldest
            && previous <= candidate
        {
            continue;
        }
        oldest = Some(candidate);
    }
    if !busy && let Some((_, task)) = oldest {
        domain.flake_trials.drivers.get_mut(&task).expect("ready procedure").phase = Phase::Selected;
        wake(domain, task);
    }
}

// Includes claim identity so equal wall times do not depend on map traversal.
type Order = (Wall, u64, u32);

fn ready(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    subject: Subject,
    existing: Option<(u64, Driver)>,
) -> Option<(u64, Order)> {
    let row = current(domain, subject)?;
    let (claim, trials) = live_trials(row)?;
    let since = claim.integrated?.at;
    let order = (since, claim.change, row.number);
    if let Some((task, driver)) = existing {
        if driver.phase != Phase::Idle {
            return None;
        }
        if trials.waited && trials.pinned == Some(driver.initial) {
            let (commit, _) =
                domain.forge.cleared_trial_landing(subject.repository, since, Some((driver.initial, driver.at)))?;
            let mut row = row.clone();
            let trials = row.trials.as_mut().expect("live trials");
            trials.pinned = Some(commit);
            // Passes are evidence for their revision; CPU already spent still counts.
            trials.passed = 0;
            keep(domain, env, decision, row);
        }
        return Some((task, order));
    }
    let (commit, at) = match trials.pinned {
        None => domain.forge.cleared_trial_landing(subject.repository, since, None)?,
        Some(commit) => (commit, pin_time(domain, subject.repository, commit).unwrap_or(since)),
    };
    if trials.pinned.is_none() || trials.job.is_some() {
        let mut row = row.clone();
        let trials = row.trials.as_mut().expect("live trials");
        trials.pinned = Some(commit);
        // There is no live controller for this saved job (for example after it was pruned).
        trials.job = None;
        keep(domain, env, decision, row);
    }
    let task = make(domain, env, Driver { subject, initial: commit, at, phase: Phase::Idle })?;
    Some((task, order))
}

fn pin_time(domain: &Domain, repository: Repository, commit: Commit) -> Option<Wall> {
    for landing in &domain.forge.landing_log(repository)?.landings {
        if landing.commit == commit {
            return Some(landing.at);
        }
    }
    None
}

fn make(domain: &mut Domain, env: &Env<Limits>, driver: Driver) -> Option<u64> {
    let Subject { project, number, claim, repository } = driver.subject;
    let seed = super::seeds::forge_reply(domain, env, procedures::SeedAsk::Procedure { project })?;
    let task = seed.number();
    domain.flake_trials.drivers.insert(task, driver).expect("fresh trial procedure");
    super::forge_procedure(
        domain,
        procedures::Up::Repair(Box::new(procedures::Repair {
            seed: *seed,
            executor: tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CODE },
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: bytes::concat(&[
                    b"Prove finding ",
                    Decimal::of(u64::from(project)).as_bytes(),
                    b"/",
                    Decimal::of(u64::from(number)).as_bytes(),
                    b" by trials",
                ]),
                parameters: Box::new([
                    tasks::Parameter::Number { name: 1, value: u64::from(number) },
                    tasks::Parameter::Number { name: 2, value: u64::from(claim) },
                    tasks::Parameter::Number { name: 3, value: forge::tag(repository.forge, repository.repository) },
                    tasks::Parameter::Bytes { name: 4, value: crate::commit_text(&driver.initial) },
                    tasks::Parameter::Number { name: 5, value: driver.at.as_nanos() },
                ]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
            holdings: Box::new([]),
        })),
    );
    Some(task)
}

pub(super) fn restored(domain: &mut Domain, context: &tasks::RunContext) {
    if context.executor != (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CODE })
        || context.requester != (tasks::Party::Deployment { project: context.project })
    {
        return;
    }
    let [
        tasks::Parameter::Number { name: 1, value: number },
        tasks::Parameter::Number { name: 2, value: claim },
        tasks::Parameter::Number { name: 3, value: tag },
        tasks::Parameter::Bytes { name: 4, value: pin },
        tasks::Parameter::Number { name: 5, value: at },
    ] = context.spec.parameters.as_ref()
    else {
        return;
    };
    let (Ok(number), Ok(claim), Some((forge, repository)), Some(initial)) =
        (u32::try_from(*number), u32::try_from(*claim), forge::untag(*tag), forge::routing::catch_up_commit(pin))
    else {
        return;
    };
    let repository = Repository { forge, repository };
    let subject = Subject { project: context.project, number, claim, repository };
    let mut phase = Phase::Idle;
    for child in &context.delegates {
        if child.executor == (tasks::Executor::Job { kind: forge::TRIAL_KIND }) {
            if let tasks::Phase::Ended(_) = child.phase {
                continue;
            }
            phase = Phase::Lost(child.task);
            break;
        }
    }
    domain
        .flake_trials
        .drivers
        .insert(context.task, Driver { subject, initial, at: Wall::from_nanos(*at), phase })
        .expect("restored trial procedure");
    due(domain, repository);
}

fn offered(domain: &Domain, child: u64) -> bool {
    if let Some(workspace) = domain.job_workspaces.get(&child) { workspace.offered } else { false }
}

fn wake(domain: &mut Domain, task: u64) {
    super::forge_procedure(domain, procedures::Up::Wake { task });
}

fn drain(domain: &mut Domain, task: u64, project: u32, child: u64) {
    domain.flake_trials.drivers.get_mut(&task).expect("draining trial procedure").phase = Phase::Draining(child);
    super::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: crate::domain::internal(u64::MAX),
            by: tasks::Party::Deployment { project },
            control: procedures::Control::Cancel(tasks::Cancel {
                task: child,
                reason: Box::new([]),
                grace: None,
                message: None,
            }),
        },
    );
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
    step: u64,
) {
    let task = context.task;
    let mut next = ProcedureStep::new(StepEnd::Wait);
    if let Some(&driver) = domain.flake_trials.drivers.get(&task) {
        match driver.phase {
            Phase::Selected => {
                if let Some(row) = current(domain, driver.subject) {
                    if let Some(member) = member(domain, context, row) {
                        next.ops = Box::new([ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) }]);
                    } else {
                        unrunnable(domain, env, decision, task, b"its trial job cannot be made");
                    }
                } else {
                    next.end = finished();
                }
            }
            Phase::Idle => {
                if current(domain, driver.subject).is_none() {
                    next.end = finished();
                }
            }
            Phase::Running(_) | Phase::Lost(_) | Phase::Draining(_) => {}
        }
    } else {
        next.end = finished();
    }
    domain.work.push(super::procedure_step(domain.config.forge_connector, task, step, CODE, next));
}

fn finished() -> StepEnd {
    StepEnd::Result(tasks::TaskResult::Report { words: Box::new([]) })
}

fn member(domain: &Domain, context: &tasks::RunContext, row: &forge::Finding) -> Option<procedures::Delegate> {
    let bound = domain.config.trial_kind?;
    let (_, trials) = live_trials(row)?;
    let signature = row.signature.as_ref()?;
    let bytes = wire::trial_spec(
        &v1::TrialRequest {
            project: row.project,
            number: row.number,
            claim: trials.claim,
            source: signature.source.clone(),
            ids: List::from_boxed(signature.ids.clone()),
            trials: trials.count.checked_sub(trials.passed)?,
        },
        &v1::CEILINGS,
    )?;
    let ceiling = temper_engine_domain_procedures::workspace::hook_timeout_max_seconds(&domain.forge, row.project);
    let deadline = Duration::from_secs(u64::from(ceiling));
    if deadline > bound.deadline
        || skein_lib::len_u64(bytes.len()) > u64::from(bound.spec)
        || bound.result < wire::TRIAL_RESULT_BYTES
    {
        return None;
    }
    let delegation = temper_engine_domain_procedures::delegates::delegation(context);
    let mut authority = temper_engine_domain_translate::change_delegate::close_authority(&delegation);
    authority.grants = Box::new([]);
    Some(procedures::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: forge::TRIAL_KIND },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes, deadline })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: wire::TRIAL_RESULT_BYTES },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: procedures::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    })
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, child: u64) {
    let Some(driver) = domain.flake_trials.drivers.get_mut(&task) else { return };
    driver.phase = Phase::Running(child);
    let subject = driver.subject;
    if let Some(row) = current(domain, subject) {
        let mut row = row.clone();
        row.trials.as_mut().expect("live trials").job = Some(child);
        keep(domain, env, decision, row);
    }
}

pub(super) fn refused(domain: &mut Domain, task: u64) {
    // Admission may be retried on the next landing or restart. The pin is already kept.
    let _retired = domain.flake_trials.drivers.remove(&task);
}

pub(super) fn unrunnable(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, words: &[u8]) {
    let Some(driver) = domain.flake_trials.drivers.get_mut(&task) else { return };
    if driver.phase != Phase::Selected {
        return;
    }
    driver.phase = Phase::Idle;
    let subject = driver.subject;
    if let Some(row) = current(domain, subject) {
        let row = row.clone();
        unrun(domain, env, decision, row, words);
    }
    due(domain, subject.repository);
}

pub(super) fn ended(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: &tasks::TaskRecord) {
    if task.executor() == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CODE }) {
        if let Some(driver) = domain.flake_trials.drivers.remove(&task.number) {
            due(domain, driver.subject.repository);
        }
        return;
    }
    if task.executor() != (tasks::Executor::Job { kind: forge::TRIAL_KIND }) {
        return;
    }
    let tasks::Party::Task(parent) = task.requester else { return };
    let Some(driver) = domain.flake_trials.drivers.get_mut(&parent) else { return };
    let apply = match driver.phase {
        Phase::Running(child) if child == task.number => true,
        Phase::Draining(child) | Phase::Lost(child) if child == task.number => false,
        Phase::Idle | Phase::Selected | Phase::Running(_) | Phase::Lost(_) | Phase::Draining(_) => return,
    };
    driver.phase = Phase::Idle;
    let subject = driver.subject;
    due(domain, subject.repository);
    let Some(row) = current(domain, subject) else { return };
    let mut row = row.clone();
    let trials = row.trials.as_mut().expect("live trials");
    if trials.job != Some(task.number) {
        return;
    }
    trials.job = None;
    if !apply {
        keep(domain, env, decision, row);
    } else if let tasks::Phase::Ended(ending) = &task.phase {
        match ending {
            tasks::Ending::Done(tasks::TaskResult::Job { bytes }) => {
                if let Some(result) = wire::trial_result(bytes, &v1::CEILINGS) {
                    judged(domain, env, decision, row, result);
                } else {
                    unrun(domain, env, decision, row, b"its trial job returned no usable result");
                }
            }
            tasks::Ending::Failed { reason } | tasks::Ending::Cancelled { reason, .. } => {
                unrun(domain, env, decision, row, reason);
            }
            tasks::Ending::Done(_) => unreachable!("a trial job ends with job bytes"),
        }
    }
}

/// Jig normally backs a failed worker attempt off for retry. A trial checkout
/// failure is already an unusable revision; close that job before placing another.
pub(super) fn backed_off(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: &tasks::TaskRecord) {
    if task.executor() != (tasks::Executor::Job { kind: forge::TRIAL_KIND }) {
        return;
    }
    let tasks::Party::Task(parent) = task.requester else { return };
    let Some(&driver) = domain.flake_trials.drivers.get(&parent) else { return };
    if driver.phase != Phase::Running(task.number) {
        return;
    }
    if let tasks::Phase::Held { why: tasks::Hold::Failures(_), .. }
    | tasks::Phase::Active(tasks::Active::BackingOff { .. }) = &task.phase
        && let Some(run) = task.run()
        && let Some(tasks::RetryNotice::Failed { reason, .. }) = &run.retry_notice
    {
        drain(domain, parent, driver.subject.project, task.number);
        if let Some(row) = current(domain, driver.subject)
            && let Some(trials) = &row.trials
            && trials.job == Some(task.number)
        {
            let mut row = row.clone();
            row.trials.as_mut().expect("live trials").job = None;
            unrun(domain, env, decision, row, reason.as_deref().unwrap_or(b"its trial job failed"));
        }
    }
}

fn judged(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut row: forge::Finding,
    result: v1::TrialResult,
) {
    let trials = row.trials.as_mut().expect("live trials");
    let pinned = trials.pinned.expect("job for a pinned commit");
    let before = trials.passed;
    let remaining = trials.count.saturating_sub(before);
    let valid = match &result.end {
        v1::TrialEnd::Done => result.passed == remaining,
        v1::TrialEnd::Failed(failure) => {
            result.passed < remaining && result.passed.checked_add(1) == Some(failure.trial)
        }
        v1::TrialEnd::Unrun(_) | v1::TrialEnd::Time => result.passed < remaining,
    };
    if !valid {
        unrun(domain, env, decision, row, b"its trial job returned inconsistent progress");
        return;
    }
    trials.passed = before.checked_add(result.passed).expect("passed within the count");
    trials.cpu_ms = trials.cpu_ms.saturating_add(result.cpu_ms);
    match result.end {
        v1::TrialEnd::Done => {
            row.proved = Some(forge::FindingProved {
                claim: trials.claim,
                at: env.wall,
                evidence: forge::ProofEvidence::Trials(forge::ProvedTrials {
                    count: trials.count,
                    commit: pinned,
                    cpu_ms: trials.cpu_ms,
                }),
            });
            keep(domain, env, decision, row);
        }
        v1::TrialEnd::Time => keep(domain, env, decision, row),
        v1::TrialEnd::Unrun(unrun_result) => unrun(domain, env, decision, row, &unrun_result.words),
        v1::TrialEnd::Failed(failure) => {
            trials.log = Some(failure.log);
            let trial = before.checked_add(failure.trial).expect("failed trial within the count");
            let commit = crate::commit_text(&pinned);
            let short = commit.get(..12).expect("commit has twelve digits");
            let why = bytes::concat(&[b"trial ", Decimal::of(u64::from(trial)).as_bytes(), b" failed at ", short]);
            let mut out = Queue::uncapped();
            domain.forge.return_failed_trial(&env.limits.forge, row, why, &mut out);
            forge_route::outputs(domain, env, decision, &mut out);
        }
    }
}

fn unrun(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut row: forge::Finding, words: &[u8]) {
    let trials = row.trials.as_mut().expect("live trials");
    if trials.waited {
        let mut length = words.len();
        for (at, &byte) in words.iter().enumerate() {
            if byte == b'\n' || byte == b'\r' {
                length = at;
                break;
            }
        }
        let line = forge::text::fit(words.get(..length).expect("first line"), 169, b"...");
        let line = if forge::settings::words_fit(&line, 169) { line.as_ref() } else { b"the trial job did not run" };
        forge::findings::ask_owners(&mut row, env.wall, bytes::concat(&[b"its trials could not run: ", line]));
    } else {
        trials.waited = true;
    }
    keep(domain, env, decision, row);
}

fn keep(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: forge::Finding) {
    let mut out = Queue::uncapped();
    domain.forge.commit_finding(&env.limits.forge, forge::FindingWrite { row, erase: None }, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(super) fn workspace(
    domain: &Domain,
    env: &Env<Limits>,
    context: &jig_domain_contract::parts::Preparation,
) -> Option<forge_route::WorkspacePlan> {
    let tasks::Party::Task(parent) = context.requester else { return None };
    let driver = domain.flake_trials.drivers.get(&parent)?;
    if driver.phase != Phase::Running(context.task) || driver.subject.project != context.project {
        return None;
    }
    let row = current(domain, driver.subject)?;
    let trials = row.trials.as_ref()?;
    if trials.job != Some(context.task) {
        return None;
    }
    let adopted = domain.forge.repository(driver.subject.repository)?.for_project(context.project)?;
    let item = domain.forge.publication_item(&adopted, trials.pinned?)?;
    let size = u32::try_from(item.bytes).ok()?;
    if size > env.limits.journal.run_bytes {
        return None;
    }
    let repository = forge::routing::workspace_repository(item, None, Box::new([]))?;
    Some(forge_route::WorkspacePlan::required(forge_route::RunWorkspace {
        size,
        workspace: crate::ForgeWorkspace {
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: temper_engine_domain_procedures::workspace::hook_timeout_max_seconds(
                &domain.forge,
                context.project,
            ),
            repositories: Box::new([repository]),
        },
        workstream: parent,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }))
}
