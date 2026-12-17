//! The forge's one-job procedure and task identity fences (temper/docs/design/domain/forge/warm-jobs.md, 3–6).
use super::{Domain, Env, Limits, Work, forge, tasks};
use crate::{ForgeWorkspace, ProcedureStep, StepEnd};
use alloc::boxed::Box;
use jig_domain_contract::{ops, parts, procedures};
use skein_forge::api::Repository;
use skein_lib::{Decimal, Duration, Map, Queue, Reader, Wall, bytes};
use temper_engine_domain_procedures::workspace::{RunWorkspace, WorkspacePlan};
use temper_protocol_worker_wire::{WARM_RESULT_BYTES, WARM_SPEC_BYTES, v1, warm_spec};
use v1::Record;

#[cfg(test)]
mod tests;

#[derive(Hash, Debug)]
pub(crate) struct Flights {
    parents: Map<u64, Flight>,
    current: Map<(u32, Repository), u64>,
    names: Map<u32, Box<[u8]>>,
}

#[derive(Hash, Debug)]
struct Flight {
    target: forge::WarmTarget,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Phase {
    Ready,
    Making { step: u64 },
    Running { child: u64, last_retry: Option<Retry> },
    Cancelling { child: u64 },
    Finished,
}

impl Phase {
    fn making(self, step: u64) -> bool {
        match self {
            Self::Making { step: offered } => offered == step,
            Self::Ready | Self::Running { .. } | Self::Cancelling { .. } | Self::Finished => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Retry {
    until: Wall,
    class: tasks::Class,
    count: u32,
    attempt: Option<u64>,
}

impl Flights {
    pub(crate) fn new() -> Self {
        Self { parents: Map::uncapped(), current: Map::uncapped(), names: Map::uncapped() }
    }

    pub(crate) fn configured(&self, worker: u32) -> bool {
        self.names.contains_key(&worker)
    }

    fn keep(&mut self, task: u64, target: forge::WarmTarget, phase: Phase, current: bool) {
        if current {
            self.current.insert(pair(&target), task).expect("one current warm flight per pair");
        }
        self.parents.insert(task, Flight { target, phase }).expect("one flight per warm procedure");
    }

    fn child(&self, parent: u64, child: u64) -> bool {
        let Some(flight) = self.parents.get(&parent) else { return false };
        match flight.phase {
            Phase::Running { child: job, .. } | Phase::Cancelling { child: job } => child == job,
            Phase::Ready | Phase::Making { .. } | Phase::Finished => false,
        }
    }
}

pub(super) fn workers(domain: &mut Domain, workers: &[jig_domain_core::settings::WorkerSetting]) {
    let mut names = Map::with_capacity(u32::try_from(workers.len()).expect("bounded configured workers"));
    for worker in workers {
        names.insert(worker.number, worker.name.clone()).expect("one name per worker setting");
    }
    let previous = core::mem::replace(&mut domain.warm_jobs.names, names);
    let mut out = Queue::uncapped();
    for (worker, _) in &previous {
        if !domain.warm_jobs.names.contains_key(worker) {
            domain.forge.warm_worker_withdrawn(*worker, &mut out);
        }
    }
    let mut withdrawn = skein_lib::List::uncapped();
    for (pair, _) in &domain.warm_jobs.current {
        if !domain.warm_jobs.names.contains_key(&pair.0) {
            withdrawn.push(*pair).expect("retired warm flights");
        }
    }
    for pair in withdrawn.into_boxed() {
        // Keep the parent and child identity until their own terminals.
        domain.warm_jobs.current.remove(&pair);
    }
    if !out.is_empty() {
        domain.work.push(Work::ForgeSettings(out));
    }
}

impl Domain {
    /// Whether this claimed attempt is the fenced job of a warm procedure.
    #[must_use]
    pub fn is_warm_job_attempt(&self, task: u64, attempt: u64) -> bool {
        let Some(run) = self.claimed_run(task, attempt) else { return false };
        let tasks::Party::Task(parent) = run.requester else { return false };
        run.executor == (tasks::Executor::Job { kind: forge::WARM_KIND }) && self.warm_jobs.child(parent, task)
    }
}

fn pair(target: &forge::WarmTarget) -> (u32, Repository) {
    (target.worker, target.repository)
}

pub(super) fn send(domain: &mut Domain, env: &Env<Limits>, target: forge::WarmTarget) {
    domain.warm_jobs.current.remove(&pair(&target));
    let Some(adoption) = domain.forge.repository(target.repository) else {
        return report(
            domain,
            env,
            &target,
            forge::WarmReport::Refused(b"repository is no longer adopted".as_slice().into()),
        );
    };
    let Some(worker) = domain.warm_jobs.names.get(&target.worker) else {
        return report(domain, env, &target, forge::WarmReport::Refused(b"worker is not configured".as_slice().into()));
    };
    let head = forge::commit_text(&target.head);
    let words = bytes::concat(&[
        b"Warm ",
        &adoption.owner,
        b"/",
        &adoption.name,
        b" on ",
        worker,
        b" at ",
        head.get(..12).expect("a commit has twelve digits"),
    ]);
    let Some(seed) = super::seeds::forge_reply(domain, env, procedures::SeedAsk::Procedure { project: target.project })
    else {
        return report(
            domain,
            env,
            &target,
            forge::WarmReport::Refused(b"project could not seed a procedure".as_slice().into()),
        );
    };
    let connector = domain.config.forge_connector;
    let parameters = Box::new([
        tasks::Parameter::Resource {
            name: 1,
            connector,
            resource: forge::tag(target.repository.forge, target.repository.repository),
        },
        tasks::Parameter::Bytes { name: 8, value: head },
        tasks::Parameter::Number { name: 10, value: u64::from(target.worker) },
        tasks::Parameter::Bytes { name: 11, value: target.branch.clone() },
    ]);
    domain.warm_jobs.keep(seed.number(), target, Phase::Ready, true);
    super::forge_procedure(
        domain,
        procedures::Up::Repair(Box::new(procedures::Repair {
            seed: *seed,
            executor: tasks::Executor::Procedure { connector, code: forge::WARM_CODE },
            spec: tasks::Spec { job: None, asks: false, words, parameters, inputs: Box::new([]) },
            contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
            holdings: Box::new([]),
        })),
    );
}

pub(super) fn start(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext, step: u64) {
    let task = context.task;
    let next = match domain.warm_jobs.parents.get(&task) {
        Some(flight) => match flight.phase {
            Phase::Ready => match delegate(domain, env, context, &flight.target) {
                Some(job) => {
                    domain.warm_jobs.parents.get_mut(&task).expect("warm procedure").phase = Phase::Making { step };
                    let mut next = ProcedureStep::new(StepEnd::Wait);
                    next.ops = Box::new([ops::Op::Create { batch: ops::Batch::Tasks(Box::new([job])) }]);
                    next
                }
                None => {
                    finish(
                        domain,
                        env,
                        task,
                        forge::WarmReport::Refused(b"job specification is unavailable".as_slice().into()),
                    );
                    completed()
                }
            },
            Phase::Making { .. } | Phase::Running { .. } | Phase::Cancelling { .. } => {
                ProcedureStep::new(StepEnd::Wait)
            }
            Phase::Finished => completed(),
        },
        None => completed(),
    };
    step_with(domain, task, step, next);
}

fn step_with(domain: &mut Domain, task: u64, step: u64, next: ProcedureStep) {
    domain.work.push(super::procedure_step(domain.config.forge_connector, task, step, forge::WARM_CODE, next));
}

fn completed() -> ProcedureStep {
    ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { raised: Box::new([]), words: Box::new([]) }))
}

fn delegate(
    domain: &Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    target: &forge::WarmTarget,
) -> Option<procedures::Delegate> {
    let bound = domain.config.warm_kind?;
    let repository = domain.forge.repository(target.repository)?.for_project(target.project)?;
    let bytes = warm_spec(
        &v1::WarmRequest { repository: repository.name, branch: target.branch.clone(), head: target.head },
        &v1::CEILINGS,
    )?;
    let deadline = Duration::from_millis(u64::from(env.limits.forge.hook_timeout_max_ms))
        .checked_add(Duration::from_secs(forge::WARM_UPDATE_SECONDS))?;
    if deadline > bound.deadline
        || skein_lib::len_u64(bytes.len()) > u64::from(bound.spec.min(WARM_SPEC_BYTES))
        || bound.result < WARM_RESULT_BYTES
    {
        return None;
    }
    let delegation = temper_engine_domain_procedures::delegates::delegation(context);
    let mut authority = temper_engine_domain_translate::change_delegate::close_authority(&delegation);
    authority.grants = Box::new([]);
    Some(procedures::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: forge::WARM_KIND },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes, deadline, worker: Some(target.worker) })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: WARM_RESULT_BYTES },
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

pub(super) fn made(domain: &mut Domain, task: u64, step: u64, child: u64) {
    let Some(flight) = domain.warm_jobs.parents.get_mut(&task) else { return };
    if flight.phase.making(step) {
        flight.phase = Phase::Running { child, last_retry: None };
    }
}

pub(super) fn step_refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    why: &ops::Refused,
    pending: bool,
) -> bool {
    let Some(flight) = domain.warm_jobs.parents.get(&task) else { return false };
    if !flight.phase.making(step) {
        return false;
    }
    finish(domain, env, task, forge::WarmReport::Refused(refusal_words(&why.why)));
    if pending {
        step_with(domain, task, step, completed());
    } else {
        wake(domain, task);
    }
    true
}

fn refusal_words(why: &ops::Why) -> Box<[u8]> {
    match why {
        ops::Why::Problem(problem) => problem.words(),
        ops::Why::Refusal(ops::party::Refusal::Recipe { words }) => words.clone(),
        ops::Why::Refusal(ops::party::Refusal::Unlinked { worker }) => {
            bytes::concat(&[b"worker ", Decimal::of(u64::from(*worker)).as_bytes(), b" is not linked"])
        }
        ops::Why::Denied { findings, .. } => {
            let mut words = skein_lib::List::with_capacity(512);
            forge::routing::append(&mut words, b"the project refused the job");
            forge::hold_words::findings(&mut words, findings);
            words.into_boxed()
        }
        ops::Why::Refusal(_) => b"the project refused the job".as_slice().into(),
        ops::Why::Note(_)
        | ops::Why::Moved { .. }
        | ops::Why::HoldOwner { .. }
        | ops::Why::Again { .. }
        | ops::Why::Unavailable => b"the step was not available".as_slice().into(),
    }
}

pub(super) fn repair_refused(domain: &mut Domain, env: &Env<Limits>, task: u64, why: tasks::Refusal) {
    let Some(flight) = domain.warm_jobs.parents.get(&task) else { return };
    if flight.phase == Phase::Ready {
        finish(domain, env, task, forge::WarmReport::Refused(why.words()));
        domain.warm_jobs.parents.remove(&task);
    }
}

fn wake(domain: &mut Domain, task: u64) {
    super::forge_procedure(domain, procedures::Up::Wake { task });
}

fn report(domain: &mut Domain, env: &Env<Limits>, target: &forge::WarmTarget, report: forge::WarmReport) {
    let mut out = Queue::uncapped();
    domain.forge.warm_report(target.worker, target.repository, target.head, env.now, report, &mut out);
    if !out.is_empty() {
        domain.work.push(Work::ForgeSettings(out));
    }
}

// Report to the forge only while this task still owns the pair. An older task can
// outlive a forgotten adoption or worker; its own procedure still settles.
fn report_current(domain: &mut Domain, env: &Env<Limits>, task: u64, outcome: forge::WarmReport, terminal: bool) {
    let Some(flight) = domain.warm_jobs.parents.get(&task) else { return };
    let key = pair(&flight.target);
    if domain.warm_jobs.current.get(&key) != Some(&task) {
        return;
    }
    let target = flight.target.clone();
    if terminal {
        domain.warm_jobs.current.remove(&key);
    }
    report(domain, env, &target, outcome);
}

fn finish(domain: &mut Domain, env: &Env<Limits>, task: u64, outcome: forge::WarmReport) {
    let Some(flight) = domain.warm_jobs.parents.get_mut(&task) else { return };
    flight.phase = Phase::Finished;
    report_current(domain, env, task, outcome, true);
}

pub(super) fn live(domain: &mut Domain, env: &Env<Limits>, row: &tasks::TaskRecord) {
    if row.executor() != (tasks::Executor::Job { kind: forge::WARM_KIND }) {
        return;
    }
    let tasks::Party::Task(parent) = row.requester else { return };
    let Some(flight) = domain.warm_jobs.parents.get_mut(&parent) else { return };
    let last_retry = match &mut flight.phase {
        Phase::Running { child, last_retry } if *child == row.number => last_retry,
        Phase::Ready | Phase::Making { .. } | Phase::Running { .. } | Phase::Cancelling { .. } | Phase::Finished => {
            return;
        }
    };
    if let tasks::Phase::Held { .. } = row.phase {
        let note = tasks::hold_words(None, row).expect("held job has hold words");
        held(domain, env, parent, row.number, row.project, note.bytes);
    } else if let tasks::Phase::Active(tasks::Active::BackingOff { until }) = row.phase
        && let Some(run) = row.run()
        && let Some(tasks::RetryNotice::Failed { class, count, reason, .. }) = &run.retry_notice
    {
        let retry = Retry { until, class: *class, count: *count, attempt: run.last_answer };
        if *last_retry == Some(retry) {
            return;
        }
        *last_retry = Some(retry);
        let words = bytes::copy_of(reason.as_deref().unwrap_or(b"the warm attempt failed"));
        report_current(domain, env, parent, forge::WarmReport::Retry(words), false);
    }
}

fn held(domain: &mut Domain, env: &Env<Limits>, parent: u64, child: u64, project: u32, words: Box<[u8]>) {
    domain.warm_jobs.parents.get_mut(&parent).expect("held warm flight").phase = Phase::Cancelling { child };
    report_current(domain, env, parent, forge::WarmReport::Held(words), false);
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

pub(super) fn ended(domain: &mut Domain, env: &Env<Limits>, row: &tasks::TaskRecord) {
    if row.executor()
        == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: forge::WARM_CODE })
    {
        if let Some(flight) = domain.warm_jobs.parents.get(&row.number) {
            let outcome = match flight.phase {
                Phase::Cancelling { .. } => forge::WarmReport::EndedAfterHold,
                Phase::Ready | Phase::Making { .. } | Phase::Running { .. } | Phase::Finished => {
                    forge::WarmReport::Cancelled
                }
            };
            report_current(domain, env, row.number, outcome, true);
            domain.warm_jobs.parents.remove(&row.number);
        }
        return;
    }
    if row.executor() != (tasks::Executor::Job { kind: forge::WARM_KIND }) {
        return;
    }
    let tasks::Party::Task(parent) = row.requester else { return };
    let Some(flight) = domain.warm_jobs.parents.get(&parent) else { return };
    let outcome = match flight.phase {
        Phase::Running { child, .. } if child == row.number => {
            let tasks::Phase::Ended(ending) = &row.phase else { unreachable!("ended save carries its ending") };
            match ending {
                tasks::Ending::Done(tasks::TaskResult::Job { bytes }) => decode(bytes),
                tasks::Ending::Done(_) => forge::WarmReport::Unreadable,
                tasks::Ending::Cancelled { .. } => forge::WarmReport::Cancelled,
                tasks::Ending::Failed { reason } => forge::WarmReport::Refused(reason.clone()),
            }
        }
        Phase::Cancelling { child } if child == row.number => forge::WarmReport::EndedAfterHold,
        Phase::Ready | Phase::Making { .. } | Phase::Running { .. } | Phase::Cancelling { .. } | Phase::Finished => {
            return;
        }
    };
    finish(domain, env, parent, outcome);
    wake(domain, parent);
}

fn decode(bytes: &[u8]) -> forge::WarmReport {
    if skein_lib::len_u64(bytes.len()) > u64::from(WARM_RESULT_BYTES) {
        return forge::WarmReport::Unreadable;
    }
    let mut reader = Reader::new(bytes);
    match v1::WarmResult::decode(&v1::CEILINGS, &mut reader) {
        Ok(answer) if reader.is_empty() => match answer.end {
            v1::WarmEnd::Warmed(head) => forge::WarmReport::Warmed(head.head),
            v1::WarmEnd::NoHook => forge::WarmReport::NoHook,
        },
        Ok(_) | Err(_) => forge::WarmReport::Unreadable,
    }
}

pub(super) fn restored(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) {
    let connector = domain.config.forge_connector;
    if context.executor != (tasks::Executor::Procedure { connector, code: forge::WARM_CODE })
        || context.requester != (tasks::Party::Deployment { project: context.project })
    {
        return;
    }
    let task = context.task;
    let Some(target) = restored_target(connector, context) else { return wake(domain, task) };
    let mut child = None;
    for delegate in &context.delegates {
        if delegate.executor == (tasks::Executor::Job { kind: forge::WARM_KIND })
            && let Some(job) = &delegate.spec.job
            && job.worker == Some(target.worker)
        {
            child = Some(delegate);
            break;
        }
    }
    let phase = match child {
        Some(child) => Phase::Running { child: child.task, last_retry: None },
        None if context.ended_delegates == tasks::Endings::ZERO => Phase::Ready,
        None => return wake(domain, task),
    };
    let current = domain.warm_jobs.configured(target.worker)
        && domain.forge.warm_restored(target.worker, target.repository, target.head);
    if !current && child.is_none() {
        return wake(domain, task);
    }
    domain.warm_jobs.keep(task, target, phase, current);
    if let Some(child) = child
        && let tasks::Phase::Held { source, .. } = &child.phase
    {
        let words = match source.as_deref() {
            Some(
                tasks::HoldSource::Preparation { words }
                | tasks::HoldSource::Account { words, .. }
                | tasks::HoldSource::Wait { words },
            ) => words.clone(),
            Some(tasks::HoldSource::Resource(_) | tasks::HoldSource::Effect { .. } | tasks::HoldSource::Circle(_))
            | None => b"the warm job was held".as_slice().into(),
        };
        held(domain, env, task, child.task, context.project, words);
    } else if child.is_none() {
        wake(domain, task);
    }
}

fn restored_target(connector: u16, context: &tasks::RunContext) -> Option<forge::WarmTarget> {
    let [
        tasks::Parameter::Resource { name: 1, connector: named, resource },
        tasks::Parameter::Bytes { name: 8, value: head },
        tasks::Parameter::Number { name: 10, value: worker },
        tasks::Parameter::Bytes { name: 11, value: branch },
    ] = context.spec.parameters.as_ref()
    else {
        return None;
    };
    if *named != connector {
        return None;
    }
    let (forge, repository) = forge::untag(*resource)?;
    Some(forge::WarmTarget {
        worker: u32::try_from(*worker).ok()?,
        repository: Repository { forge, repository },
        project: context.project,
        branch: branch.clone(),
        head: forge::routing::catch_up_commit(head)?,
    })
}

pub(super) fn workspace(domain: &Domain, env: &Env<Limits>, context: &parts::Preparation) -> Option<WorkspacePlan> {
    let tasks::Party::Task(parent) = context.requester else { return None };
    let flight = domain.warm_jobs.parents.get(&parent)?;
    let target = &flight.target;
    match flight.phase {
        Phase::Running { child, .. } if child == context.task && target.project == context.project => {}
        Phase::Ready | Phase::Making { .. } | Phase::Running { .. } | Phase::Cancelling { .. } | Phase::Finished => {
            return None;
        }
    }
    let adopted = domain.forge.repository(target.repository)?.for_project(target.project)?;
    let item = domain.forge.publication_item(&adopted, target.head)?;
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
