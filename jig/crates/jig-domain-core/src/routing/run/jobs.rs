//! Job preparation and claims, without agent state
//! (jig/docs/design/domain/engine/executors.md, 5; jig/docs/design/domain/engine/fleet.md, 2).

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_fleet as fleet;
use jig_domain_link::{JobBound, JobKind};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Time, Token, Wall};

use crate::{Core, Limits, Output, routing::Work};

impl Core {
    fn job_worker(&self, task: u64) -> Option<u32> {
        self.tasks.task(task)?.spec.job.as_ref()?.worker
    }

    pub(crate) fn job_worker_position(&self, task: u64) -> Option<u32> {
        let number = self.job_worker(task)?;
        Some(number.checked_sub(1).expect("an admitted job names a worker by its setting's number"))
    }

    pub(crate) fn job_available(&self, task: u64, kind: u32) -> bool {
        let Some(job) = self.config.job_declaration(kind) else { return false };
        self.fleet.job_available(Token::new(task), job, self.job_worker_position(task))
    }

    pub(crate) fn job_refusal(&self, task: u64, kind: u32) -> Option<fleet::JobRefusal> {
        let job = self.config.job_declaration(kind)?;
        self.fleet.job_refusal(Token::new(task), job, self.job_worker_position(task))
    }

    pub(crate) fn restored_named_job(&self, task: u64) -> Option<fleet::NamedJob> {
        let worker = self.job_worker_position(task)?;
        let row = self.tasks.task(task).expect("restored job task");
        let spec = row.spec.job.as_ref().expect("restored job spec");
        let tasks::Executor::Job { kind } = row.executor() else { unreachable!("restored job executor") };
        let bound = JobBound {
            kind: JobKind(kind),
            spec: u32::try_from(spec.bytes.len()).expect("stored job spec bound"),
            result: result_bound(row),
            deadline: spec.deadline,
        };
        Some(fleet::NamedJob { bound, worker })
    }
}

pub(super) fn activate(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    context: &tasks::RunContext,
    kind: u32,
) {
    let task = context.task;
    let admitted = admission_at(core, context, (env.now, env.wall), Box::new([]));
    if let Err(crate::RunAdmission::Hold(why)) = admitted {
        work.push(Work::Tasks(tasks::Event::HoldTask { task, why }));
        return;
    }
    if let Some(failure) = failure(core, task, kind) {
        // Counting requires Preparing, but does not reserve or commit an attempt.
        super::preparation::mark_preparing(core, work, task);
        work.push(Work::Tasks(tasks::Event::PreparationCounted {
            task,
            class: tasks::Class::Permanent,
            reason: failure.reason(kind),
        }));
        return;
    }
    assert!(admitted.is_ok() && core.job_available(task, kind), "a due job can prepare");
    if super::preparation::begin(core, task).is_some() {
        super::preparation::mark_preparing(core, work, task);
        work.push(Work::PlanPreparation { task, moved: false });
    } else {
        work.push(Work::Tasks(tasks::Event::HoldTask { task, why: tasks::Hold::Effects }));
    }
}

enum WorkerFailure {
    Removed(u32),
    Refused(fleet::JobRefusal),
}

impl WorkerFailure {
    fn reason(self, kind: u32) -> Box<[u8]> {
        use crate::runs::waits::alarm::{job_refusal_reason, removed_worker_reason};
        match self {
            Self::Removed(worker) => removed_worker_reason(worker),
            Self::Refused(refusal) => job_refusal_reason(kind, refusal),
        }
    }
}

fn failure(core: &Core, task: u64, kind: u32) -> Option<WorkerFailure> {
    let worker = core.job_worker(task)?;
    if crate::runs::delegation::check_job_worker(core.settings.current(), Some(worker)).is_err() {
        return Some(WorkerFailure::Removed(worker));
    }
    Some(WorkerFailure::Refused(core.job_refusal(task, kind)?))
}

/// Jobs wait for readiness findings, but deadlines hold even when their check
/// answers Wait. Hard findings use the run's resource-hold precedence.
pub(crate) fn admission(
    core: &Core,
    context: &tasks::RunContext,
    wall: Wall,
    writes: Box<[authority::Write]>,
) -> Result<(), crate::RunAdmission> {
    admission_at(core, context, (core.decision.now(), wall), writes)
}

pub(crate) fn admission_at(
    core: &Core,
    context: &tasks::RunContext,
    (now, wall): (Time, Wall),
    writes: Box<[authority::Write]>,
) -> Result<(), crate::RunAdmission> {
    check_admission(core, (context.task, context.project, &context.authority), (now, wall), writes)
}

/// The timer needs only the job's admission facts, not a copy of its run context.
pub(crate) fn ready(core: &Core, task: u64, row: &tasks::TaskRecord, kind: u32, clock: (Time, Wall)) -> bool {
    match check_admission(core, (task, row.project, &row.authority), clock, Box::new([])) {
        Ok(()) => core.job_available(task, kind) || failure(core, task, kind).is_some(),
        Err(crate::RunAdmission::Hold(_)) => true,
        Err(crate::RunAdmission::Wait(_)) => failure(core, task, kind).is_some(),
        Err(crate::RunAdmission::Allow(_)) => unreachable!("job admission has no run allowance"),
    }
}

fn check_admission(
    core: &Core,
    (task, project, authority): (u64, u32, &tasks::Authority),
    (now, wall): (Time, Wall),
    writes: Box<[authority::Write]>,
) -> Result<(), crate::RunAdmission> {
    let limits = core.authority.limits();
    let Ok(count) = u32::try_from(writes.len()) else {
        return Err(crate::RunAdmission::Hold(tasks::Hold::Effects));
    };
    if count > limits.writes {
        return Err(crate::RunAdmission::Hold(tasks::Hold::Effects));
    }
    let mut current = List::with_capacity(count);
    for mut write in writes {
        write.effect = crate::effects::resources::effect(core, project, write.effect);
        current.push(write).expect("checked write bound");
    }
    let mut findings = Queue::uncapped();
    let Some(mut task_authority) = crate::translate::run_authority(authority, limits, count != 0) else {
        return Err(crate::RunAdmission::Hold(tasks::Hold::Effects));
    };
    task_authority.budget.deadline = core.tasks.deadline(task, wall);
    let answer = authority::check_job(
        &core.authority,
        &authority::JobAsk {
            project,
            authority: task_authority,
            wall,
            credentials: core.run_credentials_check(task, now),
            writes: current.into_boxed(),
        },
        &mut findings,
    );
    if answer == authority::Answer::Allow {
        return Ok(());
    }
    let mut deadline = false;
    for finding in &findings {
        if *finding == authority::Finding::Deadline {
            deadline = true;
        }
    }
    if answer == authority::Answer::Wait && !deadline {
        return Err(crate::RunAdmission::Wait(crate::RunWait::Credential));
    }
    Err(crate::runs::state::denied(&mut findings, crate::RunWait::Credential))
}

pub(crate) fn prepared(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    context: Box<tasks::RunContext>,
    attempt: u64,
) -> Queue<Output> {
    let task = context.task;
    // Verify the current generation is grantable before the claim changes tasks.
    for number in core.run_credentials(task) {
        if core.accounts.credential_grant(*number, env.now).is_none() {
            return super::preparation::wait_for_readiness(core, work, context);
        }
    }
    let tasks::Executor::Job { kind } = context.executor else { unreachable!("prepared job") };
    if !core.job_available(task, kind) {
        return super::preparation::wait_for_readiness(core, work, context);
    }
    if !core.runs.claim_room(task) {
        return super::preparation::route_preparation_failed(
            core,
            work,
            task,
            jig_domain_brief::GatherFailure {
                fate: jig_domain_brief::GatherFate::Capacity,
                section: b"run",
                words: Box::from(b"no room for its proof".as_slice()),
            },
        );
    }
    let mut proof = super::preparation::start_proof(core, task, attempt, attempt, &[]);
    proof.credentials = super::preparation::take_credentials(core, task);
    core.runs.claim(task, proof);
    let run = job(core, task, kind);
    let pending = super::claim::Pending::new(task, attempt, tasks::Reasons::ALL, None, None, run);
    super::claim::begin(core, env, work, pending)
}

fn job(core: &Core, task: u64, kind: u32) -> crate::ClaimedRun {
    let row = core.tasks.task(task).expect("claimed job task");
    let spec = row.spec.job.as_ref().expect("job spec admitted with executor");
    let mut grants = List::with_capacity(core.accounts.credential_limit());
    for number in &core.runs.proof(task).expect("prepared job proof").credentials {
        let grant =
            core.accounts.credential_grant(*number, core.decision.now()).expect("job claim checked credentials");
        if !grants.as_slice().contains(&grant) {
            grants.push(grant).expect("bounded job credentials");
        }
    }
    crate::ClaimedRun::Job {
        kind: JobKind(kind),
        spec: spec.bytes.clone(),
        deadline: spec.deadline,
        result: result_bound(row),
        grants: grants.into_boxed(),
    }
}

fn result_bound(row: &tasks::TaskRecord) -> u32 {
    match row.contract {
        tasks::Contract::Job { bytes } => bytes,
        tasks::Contract::Report { .. }
        | tasks::Contract::Verdict { .. }
        | tasks::Contract::Change { .. }
        | tasks::Contract::Approval { .. } => unreachable!("job result contract"),
    }
}
