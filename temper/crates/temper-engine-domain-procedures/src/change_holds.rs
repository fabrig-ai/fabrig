//! Accounts retained on change holds and releases (temper/docs/design/domain/forge/change/repairs.md, 1).
use crate::{delegates, hold_words};
use alloc::boxed::Box;
use forge::routing::append;
use jig_domain_contract::ops::{DueReason, Why};
use jig_domain_contract::procedures::{ProcedureStep, StepEnd};
use jig_domain_contract::resources;
use jig_domain_core_vocabulary::{Model, authority, tasks};
use jig_domain_link::JobBound;
use skein_lib::{Env, List, Queue};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_translate::change_plan::prepared_parameter_conflict;

// Recovery commands name the task's live hold revision, not the revision
// current when the change's account was saved.
#[must_use]
pub fn decision(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
) -> ProcedureStep {
    let mut decision = delegates::compose_hold_account(forge, connector, env, task, cause, evidence, None, false);
    let words = delegates::hold_account_words(&mut decision);
    *words = delegates::change_hold_recovery(forge, task, cause, words);
    decision
}

// Choose and bound the account once before saving, including on the first
// save of a replay. A retained account no longer depends on current facts.
// A hold's save comes before its procedure decision; both reach the same root
// decision. Borrow that decision's ephemeral read evidence before saving.
pub fn fill(
    forge: &mut forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    hot: &mut forge::ChangeHot,
    pending: &Queue<forge::Request>,
) {
    let forge_change::State::Held { hold, .. } = &mut hot.change.state else { return };
    if !hold.words.is_empty() {
        return;
    }
    let task = hot.task;
    if let Some(row) = forge.change(task)
        && let forge_change::State::Held { hold: current, .. } = &row.change.state
        && current.cause == hold.cause
        && current.since == hold.since
        && current.judged == hold.judged
        && !current.words.is_empty()
    {
        hold.words.clone_from(&current.words);
        return;
    }
    let mut read = None;
    let mut replaying = None;
    let mut relay_refused = false;
    for request in pending {
        if let forge::Request::ChangeDecision {
            task: owner,
            decision: forge_change::Decision::Hold(cause),
            evidence,
            ..
        } = request
            && *owner == task
            && *cause == hold.cause
        {
            read = evidence.as_ref();
            break;
        }
        if let forge::Request::ReplayJudgement { task: owner, replay, prior_rejection } = request
            && *owner == task
            && hold.cause == replay.cause()
        {
            replaying = Some((*replay, prior_rejection.as_ref()));
            break;
        }
        if let forge::Request::RelayRefusal { task: owner } = request
            && *owner == task
            && hold.cause == forge_change::Cause::Failed
        {
            relay_refused = true;
            break;
        }
    }
    let step = delegates::compose_hold_account(forge, connector, env, task, hold.cause, read, replaying, relay_refused);
    hold.words = delegates::into_hold_account_words(step);
    forge.keep_accounted_hold(task, hold);
}

pub fn save_restored(
    forge: &mut forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    out: &mut Queue<forge::Request>,
) {
    let Some(cause) = rehold(forge, task) else { return };
    let Some(row) = forge.change(task) else { return };
    let forge_change::State::Held { hold, .. } = &row.change.state else { return };
    if hold.words.is_empty() {
        let mut hold = hold.clone();
        let step = delegates::compose_hold_account(forge, connector, env, task, cause, None, None, false);
        hold.words = delegates::into_hold_account_words(step);
        forge.keep_accounted_hold(task, &hold);
        forge.save_hold_words(task, out);
    }
}

#[must_use]
pub fn release_reason(why: DueReason) -> bool {
    why == DueReason::Released || why == DueReason::Measured
}

#[must_use]
pub fn is_release(forge: &forge::Domain, task: u64) -> bool {
    let Some(record) = forge.procedure_context(task) else { return false };
    let Some(row) = forge.change(task) else { return false };
    if !release_reason(record.due_reason) {
        return false;
    }
    let revision = record.revisions.hold;
    match &row.task_release {
        Some(release) => revision > release.revision,
        None => true,
    }
}

#[must_use]
pub fn rehold(forge: &forge::Domain, task: u64) -> Option<forge_change::Cause> {
    let task_row = forge.task_context(task)?;
    if is_release(forge, task) {
        return None;
    }
    match task_row.phase {
        tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => return None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) => {}
    }
    let row = forge.change(task)?;
    if row.change.released.is_some() {
        return None;
    }
    let forge_change::State::Held { hold: forge_change::Hold { cause: why, .. }, .. } = row.change.state else {
        return None;
    };
    Some(why)
}

#[must_use]
pub fn task_hold(task: u64, end: &StepEnd) -> resources::Up {
    let (why, source) = match end {
        StepEnd::Hold(why) => (*why, None),
        StepEnd::HoldFrom { why, source } => (*why, Some(source.clone())),
        StepEnd::Result(_) | StepEnd::Wait => unreachable!("a change hold decides a task hold"),
    };
    resources::Up::Hold { fence: None, task, why, source }
}

/// Describe a refused or failed change at the branch it concerned.
#[must_use]
pub fn reason(forge: &forge::Domain, task: u64, reason: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, reason);
    if let Some(row) = forge.change(task) {
        append(&mut words, b" for branch ");
        append(&mut words, &row.branch);
        if let Some(repository) = forge.repository(row.repository) {
            append(&mut words, b" in ");
            append(&mut words, &repository.owner);
            append(&mut words, b"/");
            append(&mut words, &repository.name);
        }
    }
    hold_words::recovery(forge, task, &mut words);
    words.into_boxed()
}

/// Start failures keep the effect's account when one is already recorded.
#[must_use]
pub fn start_refused(
    forge: &forge::Domain,
    connector: u16,
    close_kind: Option<JobBound>,
    write_kind: Option<JobBound>,
    task: u64,
) -> resources::Up {
    if let Some(row) = forge.change(task)
        && row.effect == forge_change::EffectResult::Failed
        && let Some(account) = &row.effect_account
    {
        return resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::EffectFailed,
            source: Some(Box::new(delegates::hold_source(connector, Some(account.entry), account.words.clone()))),
        };
    }
    let words = match forge.procedure_context(task) {
        Some(context) if let Some(words) = crate::registration::written_refusal(write_kind, context) => Some(words),
        Some(context) if prepared_parameter_conflict(&context.spec.parameters) => {
            Some(b"malformed prepared landing parameter 22: another source or producer was also given.".as_slice())
        }
        Some(context) if forge::routing::handed_documents(&context.spec.parameters).is_err() => {
            Some(b"malformed handed documents parameter 23: expected TASK:COMMIT.".as_slice())
        }
        Some(context) => crate::registration::close_refusal(forge, connector, close_kind, context),
        None => None,
    };
    let words = reason(
        forge,
        task,
        words.unwrap_or(b"change procedure cannot start from its repository and branch parameters"),
    );
    resources::Up::Hold {
        fence: None,
        task,
        why: tasks::Hold::Procedure,
        source: Some(Box::new(delegates::hold_source(connector, None, words))),
    }
}

/// A change keeps its roles' charters and choices (temper/docs/design/domain/forge/change/gates.md, 3).
#[must_use]
pub fn changed_charter(
    forge: &forge::Domain,
    settings: &WorkSettings,
    models: &[Model],
    connector: u16,
    task: u64,
    delegation: Option<temper_engine_domain_forge_change::Delegate>,
    refusal: &Why,
) -> Option<resources::Up> {
    use temper_engine_domain_forge_change::{Delegate, GateKind};
    let row = forge.change(task)?;
    let (role, charter, choice): (&[u8], u32, _) = match delegation {
        Some(Delegate::Gate { number, .. }) => {
            let mut kind = None;
            for gate in &row.change.gates {
                if gate.number == number {
                    kind = Some(gate.kind);
                    break;
                }
            }
            match kind {
                Some(GateKind::Agent) => (b"review", row.review_charter, &row.review_llm),
                Some(GateKind::Check) => (b"producer", row.producing_charter, &row.producing_llm),
                Some(GateKind::Person | GateKind::Follow) | None => return None,
            }
        }
        Some(Delegate::Produce | Delegate::Repair(_) | Delegate::Resolve { .. }) => {
            (b"producer", row.producing_charter, &row.producing_llm)
        }
        Some(
            Delegate::Merge { .. } | Delegate::Close | Delegate::Head { .. } | Delegate::Finish | Delegate::Land { .. },
        )
        | None => {
            return None;
        }
    };
    let model_and_speed = match refusal {
        Why::Denied { findings, .. }
            if hold_words::executor_refused(findings)
                && (!settings.rules().ceiling.delegation.kinds.contains(&authority::Executor::Charter(charter))
                    || settings.offered(charter).is_none()) =>
        {
            None
        }
        Why::Problem(tasks::Problem { why: tasks::Refusal::Llm { model, why: tasks::LlmFault::Charter }, .. }) => {
            Some((*model, None))
        }
        Why::Problem(tasks::Problem { why: tasks::Refusal::Llm { model, why: tasks::LlmFault::Speed }, .. }) => {
            let choice = choice.as_ref()?;
            let speed = crate::change::refused_speed(models, *model, choice)?;
            Some((*model, Some(speed)))
        }
        Why::Moved { .. }
        | Why::Problem(_)
        | Why::Denied { .. }
        | Why::Refusal(_)
        | Why::Note(_)
        | Why::HoldOwner { .. }
        | Why::Again { .. }
        | Why::Unavailable => {
            return None;
        }
    };
    let words = hold_words::changed_charter_words(models, role, charter, model_and_speed)?;
    Some(resources::Up::Hold {
        fence: None,
        task,
        why: tasks::Hold::Procedure,
        source: Some(Box::new(delegates::hold_source(connector, None, words))),
    })
}

#[cfg(test)]
mod tests;
