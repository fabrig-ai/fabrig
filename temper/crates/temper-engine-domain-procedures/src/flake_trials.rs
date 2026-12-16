//! Flake proof job state and decisions (temper/docs/design/domain/finding-proofs.md, 11–12).
use crate::workspace::{RunWorkspace, WorkspacePlan};
use alloc::boxed::Box;
use forge::findings::live_trials;
use jig_domain_contract::{ops, procedures};
use jig_domain_core::{ProcedureStep, StepEnd};
use jig_domain_core_vocabulary::tasks;
use jig_domain_link::JobBound;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, Duration, Env, List, Map, Queue, ReplyTo, Set, Token, Wall, bytes};
use temper_engine_domain_boundary::ForgeWorkspace;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_protocol_worker_wire::{self as wire, v1};

pub const CODE: u32 = forge::FLAKE_TRIALS_CODE;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Subject {
    pub project: u32,
    pub number: u32,
    pub claim: u32,
    pub repository: Repository,
}

/// The procedure's spec retains its initial cursor even after the landing log rolls over.
/// `waited` with this same pin means wait for a later landing; with a new pin it means retry.
#[derive(Clone, Copy, Hash, Debug)]
pub struct Driver {
    pub subject: Subject,
    pub initial: Commit,
    pub at: Wall,
    pub phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Phase {
    Idle,
    Selected,
    Running(u64),
    Lost(u64),
    Draining(u64),
}

#[derive(Hash, Debug)]
pub struct Flights {
    drivers: Map<u64, Driver>,
    changed: Set<Repository>,
}

impl Default for Flights {
    fn default() -> Self {
        Self { drivers: Map::uncapped(), changed: Set::with_capacity(u32::MAX) }
    }
}

impl Flights {
    #[must_use]
    pub fn has_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    pub fn select(&mut self, task: u64) {
        self.drivers.get_mut(&task).expect("ready procedure").phase = Phase::Selected;
    }
}

pub fn due(flights: &mut Flights, repository: Repository) {
    flights.changed.insert(repository).expect("one wake per repository");
}

pub fn kept(flights: &mut Flights, record: &forge::Stored) {
    if let forge::Stored::LandingLog(row) = record {
        due(flights, row.repository);
    } else if let forge::Stored::Verification(row) = record {
        due(flights, row.repository);
    } else if let forge::Stored::Finding(row) = record {
        if row.trials.is_some()
            && let Some(signature) = &row.signature
        {
            due(flights, signature.repository);
        }
        // A replaced claim can leave a job to drain on a different repository.
        for (_, driver) in &flights.drivers {
            if (driver.subject.project, driver.subject.number) == (row.project, row.number) {
                flights.changed.insert(driver.subject.repository).expect("one wake per repository");
            }
        }
    }
}

pub fn catch_up(flights: &mut Flights, forge: &forge::Domain) {
    for repository in &forge.trial_repositories() {
        due(flights, *repository);
    }
}

#[must_use]
pub fn current(forge: &forge::Domain, subject: Subject) -> Option<&forge::Finding> {
    let row = forge.finding(subject.project, subject.number)?;
    let (claim, _) = live_trials(row)?;
    if claim.number == subject.claim && row.signature.as_ref()?.repository == subject.repository {
        Some(row)
    } else {
        None
    }
}

/// Take one turn's wake set; effects attributed to that turn may add new wakes.
#[must_use]
pub fn take_changed(flights: &mut Flights) -> Set<Repository> {
    core::mem::replace(&mut flights.changed, Set::with_capacity(u32::MAX))
}

/// Snapshot the existing procedures before any is advanced or constructed.
#[must_use]
pub fn drivers_at(flights: &Flights, repository: Repository) -> List<(u64, Driver)> {
    let mut drivers = List::uncapped();
    for (&task, &driver) in &flights.drivers {
        if driver.subject.repository == repository {
            drivers.push((task, driver)).expect("one entry per trial procedure");
        }
    }
    drivers
}

/// The live claims at this repository, in finding order.
#[must_use]
pub fn claims_at(forge: &forge::Domain, repository: Repository) -> Option<(u32, List<(u32, u32)>)> {
    let adopted = forge.repository(repository)?;
    let project = adopted.project;
    let mut rows = List::uncapped();
    for (_, row) in forge.findings(project) {
        if let Some((claim, _)) = live_trials(row)
            && let Some(signature) = &row.signature
            && signature.repository == repository
        {
            rows.push((row.number, claim.number)).expect("one entry per trial finding");
        }
    }
    Some((project, rows))
}

// Includes claim identity so equal wall times do not depend on map traversal.
pub type Order = (Wall, u64, u32);

#[must_use]
pub fn candidate(forge: &forge::Domain, subject: Subject, existing: Option<(u64, Driver)>) -> Option<Candidate> {
    let row = current(forge, subject)?;
    let (claim, trials) = live_trials(row)?;
    let since = claim.integrated?.at;
    let order = (since, claim.change, row.number);
    if let Some((task, driver)) = existing {
        if driver.phase != Phase::Idle {
            return None;
        }
        let mut update = None;
        if trials.waited && trials.pinned == Some(driver.initial) {
            let (commit, _) =
                forge.cleared_trial_landing(subject.repository, since, Some((driver.initial, driver.at)))?;
            let mut row = row.clone();
            let trials = row.trials.as_mut().expect("live trials");
            trials.pinned = Some(commit);
            // Passes are evidence for their revision; CPU already spent still counts.
            trials.passed = 0;
            update = Some(row);
        }
        return Some(Candidate { procedure: Procedure::Existing(task), order, update });
    }
    let (commit, at) = match trials.pinned {
        None => forge.cleared_trial_landing(subject.repository, since, None)?,
        Some(commit) => (commit, pin_time(forge, subject.repository, commit).unwrap_or(since)),
    };
    let mut update = None;
    if trials.pinned.is_none() || trials.job.is_some() {
        let mut row = row.clone();
        let trials = row.trials.as_mut().expect("live trials");
        trials.pinned = Some(commit);
        // There is no live controller for this saved job (for example after it was pruned).
        trials.job = None;
        update = Some(row);
    }
    let driver = Driver { subject, initial: commit, at, phase: Phase::Idle };
    Some(Candidate { procedure: Procedure::New(driver), order, update })
}

fn pin_time(forge: &forge::Domain, repository: Repository, commit: Commit) -> Option<Wall> {
    for landing in &forge.landing_log(repository)?.landings {
        if landing.commit == commit {
            return Some(landing.at);
        }
    }
    None
}

#[derive(Debug)]
pub struct Candidate {
    pub procedure: Procedure,
    pub order: Order,
    pub update: Option<forge::Finding>,
}

#[derive(Debug)]
pub enum Procedure {
    Existing(u64),
    New(Driver),
}

/// Install a newly seeded controller and make its procedure request.
#[must_use]
pub fn make(
    flights: &mut Flights,
    connector: u16,
    driver: Driver,
    seed: procedures::RepairSeed,
    result_bytes: u32,
) -> procedures::Up {
    let Subject { project, number, claim, repository } = driver.subject;
    let task = seed.number();
    flights.drivers.insert(task, driver).expect("fresh trial procedure");
    procedures::Up::Repair(Box::new(procedures::Repair {
        seed,
        executor: tasks::Executor::Procedure { connector, code: CODE },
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
                tasks::Parameter::Bytes { name: 4, value: forge::commit_text(&driver.initial) },
                tasks::Parameter::Number { name: 5, value: driver.at.as_nanos() },
            ]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: result_bytes },
        holdings: Box::new([]),
    }))
}

pub fn restored(flights: &mut Flights, connector: u16, context: &tasks::RunContext) {
    if context.executor != (tasks::Executor::Procedure { connector, code: CODE })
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
    flights
        .drivers
        .insert(context.task, Driver { subject, initial, at: Wall::from_nanos(*at), phase })
        .expect("restored trial procedure");
    due(flights, repository);
}

#[must_use]
pub fn drain(flights: &mut Flights, task: u64, project: u32, child: u64) -> procedures::Up {
    flights.drivers.get_mut(&task).expect("draining trial procedure").phase = Phase::Draining(child);
    procedures::Up::Control {
        reply: ReplyTo::new(Token::new(u64::MAX)),
        by: tasks::Party::Deployment { project },
        control: procedures::Control::Cancel(tasks::Cancel {
            task: child,
            reason: Box::new([]),
            grace: None,
            message: None,
        }),
    }
}

/// The result of starting the current procedure step. An unavailable job also updates its finding.
#[must_use]
pub fn start(
    flights: &Flights,
    forge: &forge::Domain,
    limits: &forge::Limits,
    bound: Option<JobBound>,
    context: &tasks::RunContext,
) -> (ProcedureStep, bool) {
    let mut unrunnable = false;
    let task = context.task;
    let mut next = ProcedureStep::new(StepEnd::Wait);
    if let Some(&driver) = flights.drivers.get(&task) {
        match driver.phase {
            Phase::Selected => {
                if let Some(row) = current(forge, driver.subject) {
                    if let Some(member) = member(limits, bound, context, row) {
                        next.ops = Box::new([ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) }]);
                    } else {
                        unrunnable = true;
                    }
                } else {
                    next.end = finished();
                }
            }
            Phase::Idle => {
                if current(forge, driver.subject).is_none() {
                    next.end = finished();
                }
            }
            Phase::Running(_) | Phase::Lost(_) | Phase::Draining(_) => {}
        }
    } else {
        next.end = finished();
    }
    (next, unrunnable)
}

fn finished() -> StepEnd {
    StepEnd::Result(tasks::TaskResult::Report { raised: Box::new([]), words: Box::new([]) })
}

fn member(
    limits: &forge::Limits,
    bound: Option<JobBound>,
    context: &tasks::RunContext,
    row: &forge::Finding,
) -> Option<procedures::Delegate> {
    let bound = bound?;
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
    let ceiling = limits.hook_ceiling_seconds();
    let deadline = Duration::from_secs(u64::from(ceiling));
    if deadline > bound.deadline
        || skein_lib::len_u64(bytes.len()) > u64::from(bound.spec)
        || bound.result < wire::TRIAL_RESULT_BYTES
    {
        return None;
    }
    let delegation = crate::delegates::delegation(context);
    let mut authority = temper_engine_domain_translate::change_delegate::close_authority(&delegation);
    authority.grants = Box::new([]);
    Some(procedures::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: forge::TRIAL_KIND },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes, deadline, worker: None })),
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

pub fn made(
    flights: &mut Flights,
    forge: &mut forge::Domain,
    limits: &forge::Limits,
    task: u64,
    child: u64,
    out: &mut Queue<forge::Request>,
) {
    let Some(driver) = flights.drivers.get_mut(&task) else { return };
    driver.phase = Phase::Running(child);
    let subject = driver.subject;
    if let Some(row) = current(forge, subject) {
        let mut row = row.clone();
        row.trials.as_mut().expect("live trials").job = Some(child);
        keep(forge, limits, row, out);
    }
}

pub fn refused(flights: &mut Flights, task: u64) {
    // Admission may be retried on the next landing or restart. The pin is already kept.
    let _retired = flights.drivers.remove(&task);
}

#[must_use]
pub fn unrunnable(
    flights: &mut Flights,
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    task: u64,
    words: &[u8],
    out: &mut Queue<forge::Request>,
) -> Option<Repository> {
    let driver = flights.drivers.get_mut(&task)?;
    if driver.phase != Phase::Selected {
        return None;
    }
    driver.phase = Phase::Idle;
    let subject = driver.subject;
    if let Some(row) = current(forge, subject) {
        let row = row.clone();
        unrun(forge, env, row, words, out);
    }
    Some(subject.repository)
}

pub fn ended(
    flights: &mut Flights,
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    connector: u16,
    task: &tasks::TaskRecord,
    out: &mut Queue<forge::Request>,
) {
    if task.executor() == (tasks::Executor::Procedure { connector, code: CODE }) {
        if let Some(driver) = flights.drivers.remove(&task.number) {
            due(flights, driver.subject.repository);
        }
        return;
    }
    if task.executor() != (tasks::Executor::Job { kind: forge::TRIAL_KIND }) {
        return;
    }
    let tasks::Party::Task(parent) = task.requester else { return };
    let Some(driver) = flights.drivers.get_mut(&parent) else { return };
    let apply = match driver.phase {
        Phase::Running(child) if child == task.number => true,
        Phase::Draining(child) | Phase::Lost(child) if child == task.number => false,
        Phase::Idle | Phase::Selected | Phase::Running(_) | Phase::Lost(_) | Phase::Draining(_) => return,
    };
    driver.phase = Phase::Idle;
    let subject = driver.subject;
    due(flights, subject.repository);
    let Some(row) = current(forge, subject) else { return };
    let mut row = row.clone();
    let trials = row.trials.as_mut().expect("live trials");
    if trials.job != Some(task.number) {
        return;
    }
    trials.job = None;
    if !apply {
        keep(forge, &env.limits.forge, row, out);
    } else if let tasks::Phase::Ended(ending) = &task.phase {
        match ending {
            tasks::Ending::Done(tasks::TaskResult::Job { bytes }) => {
                if let Some(result) = wire::trial_result(bytes, &v1::CEILINGS) {
                    judged(forge, env, row, result, out);
                } else {
                    unrun(forge, env, row, b"its trial job returned no usable result", out);
                }
            }
            tasks::Ending::Failed { reason } | tasks::Ending::Cancelled { reason, .. } => {
                unrun(forge, env, row, reason, out);
            }
            tasks::Ending::Done(_) => unreachable!("a trial job ends with job bytes"),
        }
    }
}

type Backoff<'a> = (procedures::Up, Option<(forge::Finding, &'a [u8])>);

/// Jig normally backs a failed worker attempt off for retry. A trial checkout
/// failure is already an unusable revision; close that job before placing another.
#[must_use]
pub fn backed_off<'a>(
    flights: &mut Flights,
    forge: &forge::Domain,
    task: &'a tasks::TaskRecord,
) -> Option<Backoff<'a>> {
    if task.executor() != (tasks::Executor::Job { kind: forge::TRIAL_KIND }) {
        return None;
    }
    let tasks::Party::Task(parent) = task.requester else { return None };
    let &driver = flights.drivers.get(&parent)?;
    if driver.phase != Phase::Running(task.number) {
        return None;
    }
    if let tasks::Phase::Held { why: tasks::Hold::Failures(_), .. }
    | tasks::Phase::Active(tasks::Active::BackingOff { .. }) = &task.phase
        && let Some(run) = task.run()
        && let Some(tasks::RetryNotice::Failed { reason, .. }) = &run.retry_notice
    {
        let cancel = drain(flights, parent, driver.subject.project, task.number);
        if let Some(row) = current(forge, driver.subject)
            && let Some(trials) = &row.trials
            && trials.job == Some(task.number)
        {
            let mut row = row.clone();
            row.trials.as_mut().expect("live trials").job = None;
            return Some((cancel, Some((row, reason.as_deref().unwrap_or(b"its trial job failed")))));
        }
        return Some((cancel, None));
    }
    None
}

fn judged(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    mut row: forge::Finding,
    result: v1::TrialResult,
    out: &mut Queue<forge::Request>,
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
        unrun(forge, env, row, b"its trial job returned inconsistent progress", out);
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
            keep(forge, &env.limits.forge, row, out);
        }
        v1::TrialEnd::Time => keep(forge, &env.limits.forge, row, out),
        v1::TrialEnd::Unrun(unrun_result) => unrun(forge, env, row, &unrun_result.words, out),
        v1::TrialEnd::Failed(failure) => {
            trials.log = Some(failure.log);
            let trial = before.checked_add(failure.trial).expect("failed trial within the count");
            let commit = forge::commit_text(&pinned);
            let short = commit.get(..12).expect("commit has twelve digits");
            let why = bytes::concat(&[b"trial ", Decimal::of(u64::from(trial)).as_bytes(), b" failed at ", short]);
            forge.return_failed_trial(&env.limits.forge, row, why, out);
        }
    }
}

pub fn unrun(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    mut row: forge::Finding,
    words: &[u8],
    out: &mut Queue<forge::Request>,
) {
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
    keep(forge, &env.limits.forge, row, out);
}

pub fn keep(forge: &mut forge::Domain, limits: &forge::Limits, row: forge::Finding, out: &mut Queue<forge::Request>) {
    forge.commit_finding(limits, forge::FindingWrite { row, erase: None }, out);
}

#[must_use]
pub fn workspace(
    flights: &Flights,
    forge: &forge::Domain,
    env: &Env<Limits>,
    context: &jig_domain_contract::parts::Preparation,
) -> Option<WorkspacePlan> {
    let tasks::Party::Task(parent) = context.requester else { return None };
    let driver = flights.drivers.get(&parent)?;
    if driver.phase != Phase::Running(context.task) || driver.subject.project != context.project {
        return None;
    }
    let row = current(forge, driver.subject)?;
    let trials = row.trials.as_ref()?;
    if trials.job != Some(context.task) {
        return None;
    }
    let adopted = forge.repository(driver.subject.repository)?.for_project(context.project)?;
    let item = forge.publication_item(&adopted, trials.pinned?)?;
    let size = u32::try_from(item.bytes).ok()?;
    if size > env.limits.journal.run_bytes {
        return None;
    }
    let repository = forge::routing::workspace_repository(item, None, Box::new([]))?;
    Some(WorkspacePlan::required(RunWorkspace {
        size,
        workspace: ForgeWorkspace {
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
            repositories: Box::new([repository]),
        },
        workstream: parent,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }))
}
