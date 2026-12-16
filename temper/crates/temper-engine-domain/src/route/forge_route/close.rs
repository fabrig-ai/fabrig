//! Close request admission and job encoding (temper/docs/design/domain/forge/change/README.md, 1;
//! temper/docs/design/domain/worker/jobs.md; temper/docs/design/protocol/tooling.md, 4.2),
//! and failure retirement (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
use super::{Decision, Domain, Env, Limits, Work, forge, forge_change, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use jig_domain_contract::procedures;

// The change, not the failed job, owns the hold.
fn failed_delegate(domain: &Domain, task: u64) -> Option<u64> {
    let row = domain.forge.change(task)?;
    let (child, kind) = row.delegate.as_ref()?;
    let writing = *kind == forge_change::Delegate::Produce && domain.forge.written_parameter(task).is_some();
    let land = kind.is_land();
    if !writing && !land && *kind != forge_change::Delegate::Close && *kind != forge_change::Delegate::Finish {
        return None;
    }
    let forge_change::State::Held {
        was,
        hold: forge_change::Hold { cause: forge_change::Cause::Failed | forge_change::Cause::CloseRefused, .. },
    } = &row.change.state
    else {
        return None;
    };
    let held = if land {
        **was == (forge_change::State::Landing { head: was.pinned_head()? })
    } else if *kind == forge_change::Delegate::Finish {
        **was == (forge_change::State::Taking { requested: false })
    } else {
        **was == (forge_change::State::Producing { requested: true })
    };
    (held && row.delegate_status == forge_change::Status::Failed).then_some(*child)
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

/// A lost job whose lease has been disproved must not keep the retry's writer or delegate slot.
pub(super) fn retire_lost_land(context: &tasks::RunContext) -> Option<Op> {
    for child in &context.delegates {
        if child.executor == (tasks::Executor::Job { kind: forge::LAND_KIND })
            && let tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Lost), .. } = child.phase
        {
            return Some(Op::Cancel {
                task: child.task,
                reason: b"its land lease no longer holds".as_slice().into(),
                grace: None,
            });
        }
    }
    None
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
