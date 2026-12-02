//! Close request admission and job encoding (temper/docs/design/domain/forge/change/README.md, 1;
//! temper/docs/design/domain/worker/jobs.md; temper/docs/design/protocol/tooling.md, 4.2),
//! and failure retirement (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
use super::{Decision, Domain, Env, Limits, Work, forge, forge_change, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use jig_domain_contract::procedures;

pub(super) fn refusal(domain: &Domain, context: &tasks::RunContext) -> Option<&'static [u8]> {
    temper_engine_domain_procedures::registration::close_refusal(
        &domain.forge,
        domain.config.forge_connector,
        domain.config.close_kind,
        context,
    )
}

// The change, not the failed job, owns the hold.
fn failed_delegate(domain: &Domain, task: u64) -> Option<u64> {
    let row = domain.forge.change(task)?;
    let (child, kind) = row.delegate?;
    let writing = kind == forge_change::Delegate::Produce && domain.forge.written_parameter(task).is_some();
    if !writing && kind != forge_change::Delegate::Close && kind != forge_change::Delegate::Finish {
        return None;
    }
    let forge_change::State::Held {
        was,
        hold: forge_change::Hold { cause: forge_change::Cause::Failed | forge_change::Cause::CloseRefused, .. },
    } = &row.change.state
    else {
        return None;
    };
    let step = if kind == forge_change::Delegate::Finish {
        forge_change::State::Taking { requested: false }
    } else {
        forge_change::State::Producing { requested: true }
    };
    if **was == step && row.delegate_status == forge_change::Status::Failed { Some(child) } else { None }
}

pub(super) fn retire_on_hold(domain: &mut Domain, task: u64) -> Option<Op> {
    let child = failed_delegate(domain, task)?;
    domain.work.push(Work::Forge(forge::Event::RetireFailedChangeJob { task, child }));
    let row = super::relay::delegate_state(domain.forge.procedure_context(task)?, child)?;
    if let tasks::Phase::Held { why: tasks::Hold::Failures(_), .. } = row.phase {
        Some(Op::Cancel { task: child, reason: Box::from(b"its change holds on its failure".as_slice()), grace: None })
    } else {
        None
    }
}

pub(super) fn cancel(domain: &mut Domain, task: u64, part: Op) {
    let Op::Cancel { task: target, reason, grace } = part else { unreachable!("retire cancels its failed delegate") };
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: super::super::internal(u64::MAX),
            by: tasks::Party::Task(task),
            control: procedures::Control::Cancel(tasks::Cancel { task: target, reason, grace, message: None }),
        },
    );
}

// A row saved with the old job still named retires it before the release decides.
pub(super) fn retire_on_release(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    let Some(child) = failed_delegate(domain, task) else { return };
    if let Some(context) = domain.forge.procedure_context(task)
        && let Some(
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_),
        ) = super::relay::delegate_phase(context, child)
    {
        cancel(
            domain,
            task,
            Op::Cancel { task: child, reason: Box::from(b"its change was released".as_slice()), grace: None },
        );
    }
    super::super::forge_event(domain, env, decision, forge::Event::RetireFailedChangeJob { task, child });
}

// Exhausted job tries hold the producer when its escalation reaches the change
// (temper/docs/design/domain/forge/change/repairs.md).
