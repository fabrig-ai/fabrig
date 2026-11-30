//! Close request admission and job encoding (temper/docs/design/domain/forge/change/README.md, 1;
//! temper/docs/design/domain/worker/jobs.md; temper/docs/design/protocol/tooling.md, 4.2),
//! and failure retirement (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
use super::{Decision, Domain, Env, Limits, Work, forge, forge_change, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use jig_domain_contract::procedures;

pub(super) fn refusal(domain: &Domain, context: &tasks::RunContext) -> Option<&'static [u8]> {
    let mut request = None;
    let mut branch = false;
    let mut catch_up = false;
    let mut repository = None;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: 17, value } => request = Some(value.as_ref()),
            tasks::Parameter::Bytes { name: 3, .. } | tasks::Parameter::Number { name: 11, value: 1 } => branch = true,
            tasks::Parameter::Bytes { name: 16, .. } => catch_up = true,
            tasks::Parameter::Resource { name: 1, connector, resource }
                if *connector == domain.config.forge_connector =>
            {
                repository = domain.forge.repository_tag(context.project, *resource);
            }
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Number { .. } | tasks::Parameter::Resource { .. } => {}
        }
    }
    let request = request?;
    if branch || catch_up || !request.starts_with(b"{\"version\":1,\"goal\":") {
        return Some(b"malformed close request parameter 17.");
    }
    let Some(bound) = domain.config.close_kind else {
        return Some(b"change's close: job kind 4 is not declared.");
    };
    if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::CLOSE_KIND)) {
        return Some(b"change's close: its authority does not delegate to job kind 4.");
    }
    if let Some(repository) = repository
        && forge::jobs::close(&repository.name, domain.forge.close_job(repository.project), request, bound.spec)
            .is_none()
    {
        return Some(b"malformed close request parameter 17.");
    }
    None
}

// A close job uses no model and reserves none of its change's spend
// (temper/docs/design/domain/forge/change/repairs.md).
pub(super) fn authority(context: &tasks::DelegationContext) -> tasks::Authority {
    let mut authority = context.authority.clone();
    authority.budget.spend = 0;
    authority.delegation.kinds = Box::new([]);
    authority.delegation.tasks = 0;
    authority.delegation.depth = 0;
    authority
}

// The change, not the failed job, owns the hold.
fn failed_delegate(domain: &Domain, task: u64) -> Option<u64> {
    let row = domain.forge.change(task)?;
    let Some((child, kind @ (forge_change::Delegate::Close | forge_change::Delegate::Finish))) = row.delegate else {
        return None;
    };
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
    domain.work.push(Work::Forge(forge::Event::RetireFailedClose { task, child }));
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
    super::super::forge_event(domain, env, decision, forge::Event::RetireFailedClose { task, child });
}

fn failed_words(phase: &tasks::Phase) -> Option<&[u8]> {
    let tasks::Phase::Held { why, source, .. } = phase else { return None };
    preparation_words(*why, source.as_deref())
}

fn preparation_words(why: tasks::Hold, source: Option<&tasks::HoldSource>) -> Option<&[u8]> {
    let tasks::Hold::Failures(_) = why else { return None };
    let Some(tasks::HoldSource::Preparation { words }) = source else { return None };
    Some(words)
}

pub(super) fn failure_words(context: &tasks::RunContext, child: u64) -> Option<&[u8]> {
    failed_words(super::relay::delegate_phase(context, child)?)
}

// Exhausted job tries hold the producer when its escalation reaches the change
// (temper/docs/design/domain/forge/change/repairs.md).
pub(super) fn failure(context: &tasks::RunContext, child: u64, kind: &tasks::MessageKind) -> Option<tasks::Class> {
    let task = super::relay::delegate_state(context, child)?;
    if *kind != (tasks::MessageKind::Escalation { task: child, revision: task.revisions.hold }) {
        return None;
    }
    match task.phase {
        tasks::Phase::Held { why: tasks::Hold::Failures(class), .. } => Some(class),
        tasks::Phase::Held { .. }
        | tasks::Phase::Active(_)
        | tasks::Phase::Closing(_)
        | tasks::Phase::Waiting
        | tasks::Phase::Ended(_) => None,
    }
}
