//! Repair verdicts during a pending step and recovery on release read the
//! delegate's durable terminal (temper/docs/design/domain/forge/change/repairs.md, 1).
use super::{
    Decision, Delivery, Domain, Env, Limits, ProcedureStep, Record, StepEnd, Token, emit, entry_numbers, forge,
    forge_change, tasks,
};
use crate::boundary::Read;
use alloc::boxed::Box;
use jig_domain_contract::ops::DueReason;
use jig_domain_core as core;

/// A repair can end after the current step's inbox was fenced. Its verdict
/// changes the forge facts for that step without widening the inbox prefix.
pub(crate) fn saved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &core::Record) {
    let core::Record::Tasks(tasks::Stored::Ended(ended)) = record else { return };
    let tasks::Party::Task(task) = ended.requester else { return };
    let tasks::Phase::Ended(ending @ tasks::Ending::Done(tasks::TaskResult::Verdict { code, .. })) = &ended.phase
    else {
        return;
    };
    let Some(owner) = domain.forge.procedure_context(task) else { return };
    if owner.placed.is_some() || !domain.forge.procedure_pending(task) {
        return;
    }
    let Some(row) = domain.forge.change(task) else { return };
    let Some((child, ref kind @ forge_change::Delegate::Repair(_))) = row.delegate else { return };
    if ended.number != child || row.frozen() || !super::repair_verdict(kind, *code) {
        return;
    }
    let repository = row.repository;
    let base = row.base.clone();
    super::super::forge_event(domain, env, decision, result_event(task, child, kind, ending, ended.ended_at));
    // The earlier gather may have read a live repair, or no gather may remain.
    // Read current standing under the same step fence in either case.
    if !entry_numbers::reserve(
        domain,
        env,
        entry_numbers::Candidate::Change { task, repository, base, mode: entry_numbers::Change::Refresh },
    ) {
        super::start_refused(domain, task);
    }
}

pub(super) fn release_reason(why: DueReason) -> bool {
    why == DueReason::Released || why == DueReason::Measured
}

pub(super) fn is_release(domain: &Domain, task: u64) -> bool {
    let Some(record) = domain.forge.procedure_context(task) else { return false };
    let Some(row) = domain.forge.change(task) else { return false };
    if !release_reason(record.due_reason) {
        return false;
    }
    let revision = record.revisions.hold;
    match &row.task_release {
        Some(release) => revision > release.revision,
        None => true,
    }
}

/// Save the connector's release in the task release decision, before any activation
/// (temper/docs/design/domain/root.md, 4.1).
pub(in crate::route) fn release(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) -> bool {
    if !is_release(domain, task) {
        return false;
    }
    let record = domain.forge.procedure_context(task).expect("released task");
    let release = forge::TaskRelease {
        revision: record.revisions.hold,
        at: record.phase_since,
        measure: record.due_reason == DueReason::Measured,
    };
    super::close::retire_on_release(domain, env, decision, task);
    if let Some((_, _, step)) = domain.forge.offered_step(task) {
        mark_released(domain, task, step);
    }
    super::super::forge_event(domain, env, decision, forge::Event::ReleaseChange { task, release: Some(release) });
    true
}

fn mark_released(domain: &mut Domain, task: u64, step: u64) {
    let key = (task, step);
    if let Some(pending) = domain.forge_delegating.get_mut(&key) {
        pending.released = true;
    } else {
        domain
            .forge_delegating
            .insert(
                key,
                super::ChangeStep { delegate: None, relayed: None, refusal: None, released: true, passing: None },
            )
            .expect("one release per change step");
    }
}

fn starts_from_release(context: &tasks::RunContext, release: &forge::TaskRelease) -> bool {
    release_reason(context.due_reason)
        && context.revisions.hold == release.revision
        && context.phase_since == release.at
}

/// Defer this activation only while its historical terminal is being read.
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
) -> bool {
    let task = context.task;
    let Some((_, _, step)) = domain.forge.offered_step(task) else { return false };
    let _saved = release(domain, env, decision, task);
    // Released can arrive before Start. The release fences reads as soon as it
    // is told, but the matching offer still needs it for relay and recovery.
    if let Some(row) = domain.forge.change(task)
        && let Some(release) = &row.task_release
        && starts_from_release(context, release)
    {
        mark_released(domain, task, step);
    }
    let released = match domain.forge_delegating.get(&(task, step)) {
        Some(pending) => pending.released,
        None => false,
    };
    let Some(row) = domain.forge.change(task) else { return false };
    let Some((child, ref kind)) = row.delegate else { return false };
    let mut stale_question = false;
    for question in &row.questions.open {
        stale_question |= question.asker == child;
    }
    for word in &context.inbox {
        if !released
            && !stale_question
            && word.from == tasks::Party::Task(child)
            && super::change_delegate_status(&word.kind, kind).is_some()
        {
            return false;
        }
    }
    let live = match super::relay::delegate_phase(context, child) {
        Some(
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_),
        ) => true,
        Some(tasks::Phase::Ended(_)) | None => false,
    };
    if live || (!released && row.delegate_status != forge_change::Status::Unknown && !stale_question) {
        return false;
    }
    let revision = context.revisions.hold;
    let read = Read::ChangeDelegate { task, child, step, revision };
    match domain.archive_reads.insert(Some(read)) {
        Ok(waiter) => emit(
            decision,
            &env.limits,
            Delivery::Load {
                waiter: waiter.token(),
                range: crate::Range::Core(crate::CoreRange::TaskResult { task: child }),
                after: None,
            },
        ),
        Err(_) => retry(domain, env, task, step),
    }
    true
}

fn retry(domain: &mut Domain, env: &Env<Limits>, task: u64, step: u64) {
    if let Some(row) = domain.forge.change(task) {
        let bound = skein_lib::Wall::from_nanos(
            row.change.since.as_nanos().saturating_add(env.limits.forge.change_policy.stall.as_nanos()),
        );
        if env.wall >= bound {
            if let Some(context) = domain.forge.procedure_context(task).cloned()
                && !super::start_change(domain, env, &context)
            {
                super::start_refused(domain, task);
            }
            return;
        }
    }
    let until = skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(1_000_000_000));
    domain.forge.wait_change(&env.with(env.limits.forge), task, Some(until));
    domain.work.push(super::super::procedure_step(
        domain.config.forge_connector,
        task,
        step,
        super::CHANGE_CODE,
        ProcedureStep::new(StepEnd::Wait),
    ));
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Option<Box<[Record]>>,
) {
    let Some(Read::ChangeDelegate { task, child, step, revision }) = crate::archive::take_read(domain, waiter) else {
        return;
    };
    domain.archive_reads.retire(skein_lib::Id::from_token(waiter));
    let Some(record) = domain.forge.procedure_context(task) else { return };
    let Some((_, _, due)) = domain.forge.offered_step(task) else { return };
    let Some(row) = domain.forge.change(task) else { return };
    let Some((expected, ref kind)) = row.delegate else { return };
    let kind = kind.clone();
    let released_at = match &row.task_release {
        Some(release) => Some(release.at),
        None => None,
    };
    if record.revisions.hold != revision || due != step || expected != child {
        return;
    }
    let Some(rows) = rows else {
        retry(domain, env, task, step);
        return;
    };
    let mut ended = None;
    for row in rows {
        if let Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) = row
            && row.number == child
            && row.requester == tasks::Party::Task(task)
        {
            ended = Some(row);
        }
    }
    let Some(ended) = ended else {
        retry(domain, env, task, step);
        return;
    };
    let tasks::Phase::Ended(ending) = &ended.phase else {
        retry(domain, env, task, step);
        return;
    };
    if let tasks::Ending::Done(tasks::TaskResult::Change { title, words, .. }) = ending {
        super::super::forge_event(
            domain,
            env,
            decision,
            forge::Event::ProducedTitle { task, child, title: title.words.clone(), report: words.clone() },
        );
    }
    // An end recovered by a release cannot spend that release's fresh allowance.
    let ended_at = match (ended.ended_at, released_at) {
        (Some(at), Some(released)) => Some(at.max(released)),
        (at, None) => at,
        (None, Some(_)) => None,
    };
    super::super::forge_event(domain, env, decision, result_event(task, child, &kind, ending, ended_at));
    if let Some(context) = domain.forge.procedure_context(task).cloned()
        && !super::start_recovered_change(domain, env, &context, Some((child, ended_at)))
    {
        super::start_refused(domain, task);
    }
}

fn result_event(
    task: u64,
    child: u64,
    kind: &forge_change::Delegate,
    ending: &tasks::Ending,
    ended_at: Option<skein_lib::Wall>,
) -> forge::Event {
    let (status, no_change, flake, no_test, failed, cancelled, words) = terminal(ending, kind);
    forge::Event::DelegateResult {
        task,
        child,
        ended_at,
        status,
        no_change,
        flake,
        no_test,
        failed,
        lost: false,
        cancelled,
        words,
    }
}

fn terminal(
    ending: &tasks::Ending,
    kind: &forge_change::Delegate,
) -> (forge_change::Status, bool, bool, bool, bool, bool, Box<[u8]>) {
    use forge_change::Status::{Failed, Passed};
    match ending {
        tasks::Ending::Done(result) => match result {
            tasks::TaskResult::Change { words, .. } | tasks::TaskResult::Report { words } => {
                (Passed, false, false, false, false, false, words.clone())
            }
            tasks::TaskResult::Verdict { code: 1, words, .. } => {
                (Passed, false, super::repair_verdict(kind, forge::REPAIR_FLAKE), false, false, false, words.clone())
            }
            tasks::TaskResult::Verdict { code: forge::REPAIR_NO_TEST, words, .. }
                if super::repair_verdict(kind, forge::REPAIR_NO_TEST) =>
            {
                (Passed, false, false, true, false, false, words.clone())
            }
            tasks::TaskResult::Verdict { words, .. } => (Failed, false, false, false, false, false, words.clone()),
            tasks::TaskResult::NoChange { words } => (Passed, true, false, false, false, false, words.clone()),
            tasks::TaskResult::Failure { reason } => (Failed, false, false, false, true, false, reason.clone()),
            tasks::TaskResult::Job { bytes } => (Passed, false, false, false, false, false, bytes.clone()),
            tasks::TaskResult::Approved { words, .. } => {
                (Failed, false, false, false, false, false, words.clone().unwrap_or_default())
            }
        },
        tasks::Ending::Failed { reason } => (Failed, false, false, false, true, false, reason.clone()),
        tasks::Ending::Cancelled { reason, .. } => (Failed, false, false, false, false, true, reason.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recovered_repair_flake_keeps_its_words_and_is_not_a_failure() {
        let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
            code: forge::REPAIR_FLAKE,
            fields: Box::new([]),
            words: b"test a::t x passed again".as_slice().into(),
        });
        assert_eq!(
            terminal(&ending, &forge_change::Delegate::Repair(forge_change::Repair::Landing { gate: 0 })),
            (
                forge_change::Status::Passed,
                false,
                true,
                false,
                false,
                false,
                b"test a::t x passed again".as_slice().into()
            )
        );
        assert!(!terminal(&ending, &forge_change::Delegate::Gate { number: 1, head: [0; 32] }).2);
    }

    #[test]
    fn a_recovered_repair_no_test_keeps_its_words_and_is_not_a_failure() {
        let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
            code: forge::REPAIR_NO_TEST,
            fields: Box::new([]),
            words: b"the build failed before tests".as_slice().into(),
        });
        assert_eq!(
            terminal(&ending, &forge_change::Delegate::Repair(forge_change::Repair::Landing { gate: 0 })),
            (
                forge_change::Status::Passed,
                false,
                false,
                true,
                false,
                false,
                b"the build failed before tests".as_slice().into()
            )
        );
        assert_eq!(
            terminal(&ending, &forge_change::Delegate::Repair(forge_change::Repair::Ci)).0,
            forge_change::Status::Failed
        );
    }

    #[test]
    fn a_recovered_negative_verdict_is_still_negative() {
        let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
            code: 2,
            fields: Box::new([]),
            words: b"Needs a repair".as_slice().into(),
        });
        assert_eq!(
            terminal(&ending, &forge_change::Delegate::Gate { number: 1, head: [0; 32] }),
            (forge_change::Status::Failed, false, false, false, false, false, b"Needs a repair".as_slice().into())
        );
    }
}
