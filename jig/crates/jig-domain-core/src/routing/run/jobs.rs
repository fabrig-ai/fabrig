//! Job preparation and claims, without agent state
//! (jig/docs/design/domain/engine/executors.md, 5).

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall};

use crate::{Core, Event, Limits, Request, routing::Work};

impl Core {
    pub(crate) fn job_declaration(&self, kind: u32) -> Option<jig_domain_link::JobBound> {
        for job in &self.jobs {
            if job.kind.0 == kind {
                return Some(*job);
            }
        }
        None
    }

    pub(crate) fn job_available(&self, task: u64, kind: u32) -> bool {
        let Some(job) = self.job_declaration(kind) else { return false };
        self.fleet.job_available(Token::new(task), job)
    }
}

pub(crate) fn activate(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    context: Box<tasks::RunContext>,
) -> Queue<Request> {
    let task = context.task;
    let Some(_) = super::preparation::begin(core, task) else {
        work.push(Work::Event(Event::Tasks(tasks::Event::Hold { task, why: tasks::Hold::Effects })));
        return Queue::uncapped();
    };
    assert!(core.contexts.insert(task, context).is_ok(), "bounded activation context");
    work.push(Work::Event(Event::Tasks(tasks::Event::Prepare {
        reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Acknowledge)),
        task,
    })));
    super::briefs::plan(core, env, work, task, List::with_capacity(0))
}

/// Jobs wait for readiness findings, but deadlines hold even when their check
/// answers Wait. Hard findings use the run's resource-hold precedence.
pub(crate) fn admission(
    core: &Core,
    context: &tasks::RunContext,
    wall: Wall,
    writes: Box<[authority::Write]>,
) -> Result<(), crate::RunAdmission> {
    admission_at(core, context, (core.run_now, wall), writes)
}

pub(crate) fn admission_at(
    core: &Core,
    context: &tasks::RunContext,
    (now, wall): (Time, Wall),
    writes: Box<[authority::Write]>,
) -> Result<(), crate::RunAdmission> {
    let mut current = List::with_capacity(core.authority.limits().writes);
    for mut write in writes {
        write.effect = crate::effects::resources::effect(core, context.project, write.effect);
        if current.push(write).is_err() {
            return Err(crate::RunAdmission::Hold(tasks::Hold::Effects));
        }
    }
    let mut findings = Queue::uncapped();
    let mut task_authority = crate::translate::tasks_authority(&context.authority);
    task_authority.budget.deadline = core.tasks.deadline(context.task, wall);
    let answer = authority::check_job(
        &core.authority,
        &authority::JobAsk {
            project: context.project,
            authority: task_authority,
            wall,
            credentials: core.run_credentials_check(context.task, now),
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
    writes: Box<[authority::Write]>,
) -> Queue<Request> {
    let task = context.task;
    match admission(core, &context, env.wall, writes) {
        Ok(()) => {}
        Err(crate::RunAdmission::Wait(_)) => return super::preparation::wait_for_readiness(core, work, context),
        Err(crate::RunAdmission::Hold(why)) => return super::preparation::hold(core, work, task, why),
        Err(crate::RunAdmission::Allow(_)) => unreachable!("job admission has no run allowance"),
    }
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
    if !core.proofs.contains_key(&task) && core.proofs.len() == core.proofs.capacity() {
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
    if let Some(previous) = core.proofs.insert(task, proof).expect("claim proof room checked") {
        assert!(core.replaced.insert(task, previous) == Ok(None), "one pending replacement per task");
    }
    drop(core.contexts.remove(&task));
    assert!(
        core.claiming.insert(task, (attempt, tasks::Reasons::ALL, None, None)) == Ok(None),
        "one pending claim per task"
    );
    let workspace = core.brief_workspaces.get_mut(&task).expect("prepared job workspace");
    let writes = core::mem::replace(&mut workspace.holds, Box::new([]));
    work.push(Work::Event(Event::Tasks(tasks::Event::Claim {
        session_end: None,
        offered: jig_domain_tasks::Reasons::ALL,
        reasons: jig_domain_tasks::Reasons::FIRST,
        reply_to: ReplyTo::new(Token::new(task)),
        task,
        attempt,
        budget: 0,
        account: None,
        resumed: false,
        fresh: None,
        writes,
    })));
    Queue::uncapped()
}

/// The connector handoff carries the start of a claimed job.
pub(crate) fn claimed(core: &mut Core, task: u64, attempt: u64, out: &mut Queue<Request>) {
    let _attempt = core.preparation_attempts.remove(&task);
    let workspace = core.brief_workspaces.remove(&task).expect("claimed job workspace").parts;
    let row = core.tasks.task(task).expect("claimed job task");
    let kind = match row.executor {
        tasks::Executor::Job { kind } => jig_domain_link::JobKind(kind),
        tasks::Executor::Agent { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => {
            unreachable!("job claim handoff")
        }
    };
    let spec = row.spec.job.as_ref().expect("job spec admitted with executor");
    let result = match row.contract {
        tasks::Contract::Job { bytes } => bytes,
        tasks::Contract::Report { .. }
        | tasks::Contract::Verdict { .. }
        | tasks::Contract::Change { .. }
        | tasks::Contract::Approval { .. } => unreachable!("job result contract"),
    };
    let mut grants = List::with_capacity(core.accounts.credential_limit());
    for number in core.run_credentials(task) {
        let grant = core.accounts.credential_grant(*number, core.run_now).expect("job claim checked credentials");
        if !grants.as_slice().contains(&grant) {
            grants.push(grant).expect("bounded job credentials");
        }
    }
    let grants = grants.into_boxed();
    for &connector in core.connectors.as_ref() {
        out.push(Request::Ask {
            connector,
            ask: crate::Ask::JobClaimed {
                task,
                attempt,
                kind,
                spec: spec.bytes.clone(),
                deadline: spec.deadline,
                result,
                grants: grants.clone(),
                workspace: workspace.clone(),
            },
        });
    }
}
