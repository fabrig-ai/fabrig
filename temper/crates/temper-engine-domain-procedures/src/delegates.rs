//! Decisions about a change's current delegates, and its held and ended results.
use alloc::boxed::Box;
use forge::change_words::{CONTEXT_OPENING, REVIEW_BASE_PARAMETER, delegate_words, repair_flake, repair_no_test};
use forge::commit_text;
use forge::routing::{append, child_authority, decimal, gate_executor};
use jig_domain_contract::procedures::{self, Delegate, ProcedureStep, StepEnd};
use jig_domain_contract::{ops::Op, settings::Budgets};
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use jig_domain_link::JobBound;
use skein_lib::{Env, List};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::change_delegate::{JobRoom, close_authority, review_llm};
use temper_engine_domain_translate::{CHANGE_CODE, CHANGE_RESULT_ENVELOPE_BYTES};

const PRODUCING_CHANGE_KIND: u16 = 2;

/// jig owns both the descendant ledger and remaining spend; take a fresh snapshot.
#[must_use]
pub fn change_authority_lack(forge: &forge::Domain, task: u64) -> Option<forge_change::AuthorityHold> {
    use forge_change::{AuthorityHold, AuthorityLack};
    let context = forge.task_context(task)?;
    let (lack, had) = if context.tasks_left == 0 {
        (AuthorityLack::Tasks, u64::from(context.authority.delegation.tasks))
    } else if context.authority.delegation.depth == 0 {
        (AuthorityLack::Depth, 0)
    } else {
        let available = context
            .numbers
            .budget
            .saturating_sub(context.numbers.spent)
            .saturating_sub(context.numbers.spent_below)
            .saturating_sub(context.numbers.reserved);
        if available > forge.minimum_run_spend() {
            return None;
        }
        (AuthorityLack::Spend, available)
    };
    Some(AuthorityHold { recovery: change_recovery(forge, task)?, lack, had, released: false })
}

#[must_use]
pub fn change_recovery(forge: &forge::Domain, task: u64) -> Option<forge_change::AuthorityRecovery> {
    let row = forge.task_context(task)?;
    Some(forge_change::AuthorityRecovery {
        task,
        spec: row.revisions.spec,
        hold: row.revisions.hold.checked_add(1)?,
        // made includes the change itself; that count admits one more descendant.
        tasks: u64::from(row.authority.delegation.tasks.saturating_sub(row.tasks_left)) + 1,
    })
}

#[must_use]
pub fn change_spend(forge: &forge::Domain, task: u64) -> Option<forge_change::DelegateSpend> {
    let context = forge.task_context(task)?;
    let row = forge.change(task)?;
    let left = context
        .numbers
        .budget
        .saturating_sub(context.numbers.spent)
        .saturating_sub(context.numbers.spent_below)
        .saturating_sub(context.numbers.reserved);
    Some(forge_change::DelegateSpend {
        recovery: change_recovery(forge, task)?,
        left,
        coding: forge.charter_floor(row.producing_charter)?,
        review: forge.charter_floor(row.review_charter)?,
    })
}

#[must_use]
pub fn change_delegate_running(forge: &forge::Domain, task: u64) -> bool {
    let Some(row) = forge.change(task) else { return false };
    let Some((child, _)) = row.delegate else { return false };
    let Some(context) = forge.task_context(task) else { return false };
    let Some(child) = delegate_context(context, child) else { return false };
    match &child.phase {
        tasks::Phase::Active(active) | tasks::Phase::Held { was: tasks::Was::Active(active), .. } => match active {
            tasks::Active::Claimed { .. } | tasks::Active::Running { .. } => true,
            tasks::Active::Idle | tasks::Active::Due | tasks::Active::Preparing | tasks::Active::BackingOff { .. } => {
                false
            }
        },
        tasks::Phase::Closing(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => true,
        tasks::Phase::Waiting | tasks::Phase::Held { was: tasks::Was::Waiting, .. } | tasks::Phase::Ended(_) => false,
    }
}

#[must_use]
pub fn change_delegate_live(forge: &forge::Domain, connector: u16, task: u64) -> bool {
    let Some(owner) = forge.task_context(task) else { return false };
    for child in &owner.delegates {
        if pushing_kind(connector, child.executor, &child.contract) {
            match child.phase {
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Held { .. }
                | tasks::Phase::Closing(_) => {
                    return true;
                }
                tasks::Phase::Ended(_) => {}
            }
        }
    }
    false
}

/// The parent's procedure facts retain the live coding child, even before its first claim.
#[must_use]
pub fn change_pushing_child(forge: &forge::Domain, connector: u16, child: u64) -> bool {
    for context in &forge.procedure_contexts() {
        for delegate in &context.delegates {
            if delegate.task == child {
                return pushing_kind(connector, delegate.executor, &delegate.contract);
            }
        }
    }
    if let Some(context) = forge.task_context(child) {
        return pushing_kind(connector, context.executor, &context.contract);
    }
    false
}

fn pushing_kind(number: u16, executor: tasks::Executor, contract: &tasks::Contract) -> bool {
    match contract {
        tasks::Contract::Change { connector, kind, .. } => *connector == number && *kind == 2,
        tasks::Contract::Job { .. } => {
            executor == (tasks::Executor::Job { kind: forge::MERGE_KIND })
                || executor == (tasks::Executor::Job { kind: forge::CLOSE_KIND })
                || executor == (tasks::Executor::Job { kind: forge::HEAD_KIND })
                || executor == (tasks::Executor::Job { kind: forge::WRITE_KIND })
                || executor == (tasks::Executor::Job { kind: forge::LAND_KIND })
        }
        tasks::Contract::Report { .. } | tasks::Contract::Approval { .. } | tasks::Contract::Verdict { .. } => false,
    }
}

#[must_use]
pub fn change_landing_words(
    forge: &forge::Domain,
    task: u64,
    merge: &skein_forge::api::Commit,
    pull: u64,
    bound: u32,
) -> Box<[u8]> {
    temper_engine_domain_translate::landing_result::words(
        forge,
        task,
        merge,
        Some(pull),
        bound,
        change_cancelled(forge, task),
    )
}

#[must_use]
pub fn change_cancelled(forge: &forge::Domain, task: u64) -> bool {
    let Some(row) = forge.task_context(task) else { return false };
    let ending = match &row.phase {
        tasks::Phase::Closing(closing) | tasks::Phase::Held { was: tasks::Was::Closing(closing), .. } => {
            &closing.ending
        }
        tasks::Phase::Ended(ending) => ending,
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => return false,
    };
    match ending {
        tasks::Ending::Cancelled { .. } => true,
        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } => false,
    }
}

/// Explain a failed review in the same decision that holds its change.
#[must_use]
pub fn review_failure_message(forge: &forge::Domain, env: &Env<Limits>, task: u64) -> Option<Op> {
    let row = forge.change(task)?;
    let context = forge.task_context(task)?;
    let tasks::Party::Task(requester) = context.requester else { return None };
    let mut reason = None;
    for failure in &row.change.gate_failures {
        if failure.count < forge_change::REVIEW_ATTEMPTS {
            continue;
        }
        for remark in &row.gate_remarks {
            if remark.number == failure.number && Some(remark.head) == row.change.last_head {
                let mut words = List::with_capacity(env.limits.tasks.message_bytes);
                append(&mut words, b"No verdict was recorded after ");
                append(&mut words, &decimal(u64::from(failure.count)));
                append(
                    &mut words,
                    b" attempts. Release to request a fresh review of this commit. The last review reported ",
                );
                append(&mut words, &remark.words);
                reason = Some(words.into_boxed());
                break;
            }
        }
        if reason.is_some() {
            break;
        }
    }
    Some(Op::Message { task: requester, kind: tasks::MessageKind::Words, words: reason? })
}

#[must_use]
pub fn authority_hold_message(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::AuthorityHold,
) -> Option<Op> {
    let context = forge.task_context(task)?;
    let tasks::Party::Task(target) = context.requester else { return None };
    let mut words = List::with_capacity(env.limits.tasks.message_bytes);
    append(&mut words, &forge_change::authority_words(cause));
    Some(Op::Message { task: target, kind: tasks::MessageKind::Words, words: words.into_boxed() })
}

#[must_use]
pub fn producer_failure_words(forge: &forge::Domain, task: u64) -> Option<(tasks::Hold, &[u8])> {
    let row = forge.change(task)?;
    let forge_change::State::Held { was, .. } = &row.change.state else { return None };
    let (category, producing) = match was.as_ref() {
        forge_change::State::Producing { .. } => (tasks::Hold::EffectFailed, true),
        forge_change::State::Gating { .. } | forge_change::State::Judging { .. } => (tasks::Hold::EffectFailed, false),
        forge_change::State::Repairing { .. }
        | forge_change::State::WaitingProducer { .. }
        | forge_change::State::Resolving { .. } => (tasks::Hold::Procedure, false),
        forge_change::State::Taking { .. }
            if let Some(forge::ChangeSource { finish: Some(_), .. }) = &row.opened_source =>
        {
            (tasks::Hold::EffectFailed, false)
        }
        forge_change::State::Taking { .. }
        | forge_change::State::Opening { .. }
        | forge_change::State::Recreating { .. }
        | forge_change::State::Reopening { .. }
        | forge_change::State::Checking { .. }
        | forge_change::State::Ready { .. }
        | forge_change::State::Preparing { .. }
        | forge_change::State::CancellingGates { .. }
        | forge_change::State::Queued { .. }
        | forge_change::State::First { .. }
        | forge_change::State::Updating { .. }
        | forge_change::State::Landing { .. }
        | forge_change::State::Landed { .. }
        | forge_change::State::NoChange { .. }
        | forge_change::State::Ended
        | forge_change::State::WaitingCopy { .. }
        | forge_change::State::Held { .. }
        | forge_change::State::Red { .. }
        | forge_change::State::Cleared { .. }
        | forge_change::State::Uncleared { .. } => return None,
    };
    let words = match &row.producer_failure {
        Some(words) if !words.is_empty() => words,
        Some(_) | None if producing && row.delegate_status == forge_change::Status::Failed => {
            b"producer failed for good without an account".as_slice()
        }
        Some(_) | None => return None,
    };
    Some((category, words))
}

#[must_use]
pub fn retained_change_account(forge: &forge::Domain, task: u64, cause: forge_change::Cause) -> Option<&[u8]> {
    let row = forge.change(task)?;
    if let forge_change::State::Held { hold, .. } = &row.change.state
        && hold.cause == cause
        && !hold.words.is_empty()
    {
        return Some(&hold.words);
    }
    None
}

#[must_use]
pub fn change_hold_recovery(forge: &forge::Domain, task: u64, cause: forge_change::Cause, account: &[u8]) -> Box<[u8]> {
    let revision = if let Some(row) = forge.task_context(task) { row.revisions.hold.saturating_add(1) } else { 1 };
    if let forge_change::Cause::Authority(cause) = cause {
        return forge_change::authority_recovery(cause, revision, account);
    }
    // Forge drift and the generic fallback offer the revision-addressed release
    // and cancellation commands. Dedicated accounts retain their own way out.
    if cause.kind() == forge_change::Kind::Forge || account.starts_with(forge::hold_account::fallback_reason(cause)) {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        append(&mut words, account);
        forge::hold_words::append_recovery(task, revision, &mut words);
        return words.into_boxed();
    }
    Box::from(account)
}

#[must_use]
#[expect(clippy::too_many_arguments, reason = "the account takes the prior replay and the current cause and evidence")]
pub fn compose_hold_account(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
    replay: Option<(forge_change::Replay, &[u8])>,
    relay_refused: bool,
) -> ProcedureStep {
    let mut step = if relay_refused
        && let Some(row) = forge.change(task)
        && let Some(words) = &row.producer_failure
    {
        hold_decision(forge, connector, env, task, tasks::Hold::EffectFailed, words.clone())
    } else {
        change_hold_step(forge, connector, env, task, cause, evidence)
    };
    if retained_change_account(forge, task, cause).is_none() {
        let words = hold_account_words(&mut step);
        *words = match replay {
            Some((replay, prior)) => forge::hold_account::replay(replay, words, prior),
            None => forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"..."),
        };
    }
    step
}

#[must_use]
pub fn into_hold_account_words(step: ProcedureStep) -> Box<[u8]> {
    let StepEnd::HoldFrom { source, .. } = step.end else { unreachable!("change hold has an account") };
    let tasks::HoldSource::Account { words, .. } = *source else { unreachable!("change hold has words") };
    words
}

pub fn hold_account_words(step: &mut ProcedureStep) -> &mut Box<[u8]> {
    let StepEnd::HoldFrom { source, .. } = &mut step.end else { unreachable!("change hold has an account") };
    let tasks::HoldSource::Account { words, .. } = source.as_mut() else { unreachable!("change hold has words") };
    words
}

#[must_use]
pub fn cancel_change_gates(forge: &forge::Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Gate { head: live, .. })) if live == head => Some(child),
            Some(_) | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"CI failed at head ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { card: None, ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

#[must_use]
pub fn cancel_change_repair(forge: &forge::Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Repair(_))) if change_has_delegate(forge, task, child) => Some(child),
            Some((
                _,
                forge_change::Delegate::Produce
                | forge_change::Delegate::Close
                | forge_change::Delegate::Head { .. }
                | forge_change::Delegate::Land { .. }
                | forge_change::Delegate::Finish
                | forge_change::Delegate::Repair(_)
                | forge_change::Delegate::Resolve { .. }
                | forge_change::Delegate::Gate { .. }
                | forge_change::Delegate::Merge { .. },
            ))
            | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"CI passed at head ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { card: None, ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

#[must_use]
pub fn cancel_moved_change_delegate(forge: &forge::Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Resolve { .. } | forge_change::Delegate::Repair(_)))
                if change_has_delegate(forge, task, child) =>
            {
                Some(child)
            }
            Some((
                _,
                forge_change::Delegate::Produce
                | forge_change::Delegate::Close
                | forge_change::Delegate::Head { .. }
                | forge_change::Delegate::Land { .. }
                | forge_change::Delegate::Finish
                | forge_change::Delegate::Repair(_)
                | forge_change::Delegate::Resolve { .. }
                | forge_change::Delegate::Gate { .. }
                | forge_change::Delegate::Merge { .. },
            ))
            | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"the change's head moved to ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { card: None, ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

#[must_use]
pub fn change_result_bound(forge: &forge::Domain, task: u64) -> u32 {
    change_contract_words(forge, task)
        .saturating_sub(u32::try_from(CHANGE_RESULT_ENVELOPE_BYTES).expect("result envelope fits u32"))
}

fn change_contract_words(forge: &forge::Domain, task: u64) -> u32 {
    match forge.task_context(task) {
        Some(row) => match row.contract {
            tasks::Contract::Change { words, .. } => words,
            tasks::Contract::Job { .. }
            | tasks::Contract::Approval { .. }
            | tasks::Contract::Report { .. }
            | tasks::Contract::Verdict { .. } => 0,
        },
        None => 0,
    }
}

/// Read raised lines from the once-written terminal, not a replayable inbox
/// prefix. The producing contract is shared by production, repairs and
/// resolutions; a gate has a verdict contract even when it runs on an agent.
#[must_use]
pub fn produced_raised(
    forge: &forge::Domain,
    connector: u16,
    result_bytes: u32,
    row: &tasks::TaskRecord,
) -> Option<forge::Event> {
    let tasks::Party::Task(task) = row.requester else { return None };
    if let tasks::Contract::Change { connector: producing_connector, kind: PRODUCING_CHANGE_KIND, .. } = row.contract
        && producing_connector == connector
        && let tasks::Phase::Ended(tasks::Ending::Done(result)) = &row.phase
        && !result.raised().is_empty()
        && forge.change(task).is_some()
    {
        let bound = change_contract_words(forge, task).min(result_bytes);
        Some(forge::Event::ProducedRaised { task, lines: result.raised().into(), bound })
    } else {
        None
    }
}

#[must_use]
pub fn change_raised(forge: &forge::Domain, task: u64, result_bytes: u32) -> Box<[u8]> {
    let row = forge.change(task).expect("change result has a retained row");
    row.raised.result(change_contract_words(forge, task).min(result_bytes))
}

#[expect(clippy::manual_find, reason = "scan the offered delegates without callbacks")]
#[must_use]
pub fn delegate_context(context: &tasks::RunContext, task: u64) -> Option<&tasks::DelegateState> {
    for delegate in &context.delegates {
        if delegate.task == task {
            return Some(delegate);
        }
    }
    None
}

#[must_use]
pub fn change_has_delegate(forge: &forge::Domain, task: u64, child: u64) -> bool {
    let Some(context) = forge.procedure_context(task) else { return false };
    let Some(delegate) = delegate_context(context, child) else { return false };
    match &delegate.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => true,
        tasks::Phase::Ended(_) => false,
    }
}

#[must_use]
pub fn change_has_live_delegates(forge: &forge::Domain, task: u64) -> bool {
    match forge.task_context(task) {
        Some(row) => !row.delegates.is_empty(),
        None => false,
    }
}

#[must_use]
pub fn cancel_completed_change(forge: &forge::Domain, env: &Env<Limits>, task: u64, reason: &[u8]) -> ProcedureStep {
    let mut cancels = List::with_capacity(env.limits.tasks.delegates);
    if let Some(row) = forge.task_context(task) {
        for delegate in &row.delegates {
            if !change_cancelled(forge, delegate.task) {
                cancels
                    .push(Op::Cancel { task: delegate.task, reason: reason.into(), grace: None })
                    .expect("live delegates bound the completed change's cancels");
            }
        }
    }
    ProcedureStep { card: None, ops: cancels.into_boxed(), ..ProcedureStep::new(StepEnd::Wait) }
}

/// Finish a landed change, requiring a retained pull identity only for the pull request route.
#[must_use]
pub fn finish_change_step(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    merge: &skein_forge::api::Commit,
) -> ProcedureStep {
    let pull = match forge.change(task) {
        Some(row) if row.direct || row.pull.is_some() => {
            if row.direct {
                None
            } else {
                row.pull
            }
        }
        Some(_) | None => {
            let words = b"landed change has no retained pull request identity".as_slice().into();
            return hold_decision(forge, connector, env, task, tasks::Hold::Procedure, words);
        }
    };
    ProcedureStep::new(StepEnd::Result(landed_change(
        forge,
        connector,
        task,
        merge,
        pull,
        env.limits.tasks.result_bytes,
    )))
}

#[must_use]
pub fn landed_change(
    forge: &forge::Domain,
    connector: u16,
    task: u64,
    merge: &[u8; 32],
    pull: Option<u64>,
    result_bytes: u32,
) -> tasks::TaskResult {
    let row = forge.change(task).expect("landed change");
    let bound = change_result_bound(forge, task);
    // As with worker_link::settled_resource, the branch result names its repository.
    let (kind, resource) = match pull {
        Some(pull) => (1, pull),
        None => (2, u64::from(row.repository.repository)),
    };
    tasks::TaskResult::Change {
        raised: change_raised(forge, task, result_bytes),
        connector,
        kind,
        resource,
        title: tasks::ChangeTitle::new(forge::text::fit(
            &row.title,
            usize::try_from(bound).expect("result bound"),
            "…".as_bytes(),
        )),
        words: temper_engine_domain_translate::landing_result::words(
            forge,
            task,
            merge,
            pull,
            bound,
            change_cancelled(forge, task),
        ),
    }
}

#[must_use]
pub fn cancel_change_producer(forge: &forge::Domain, task: u64) -> ProcedureStep {
    let Some(row) = forge.change(task) else { return ProcedureStep::new(StepEnd::Wait) };
    let Some((child, forge_change::Delegate::Produce)) = row.delegate else { return ProcedureStep::new(StepEnd::Wait) };
    let Some(head) = forge.start_conflict(task) else { return ProcedureStep::new(StepEnd::Wait) };
    let mut reason = List::with_capacity(64);
    append(&mut reason, b"its early start conflicts with ");
    for byte in &head[..4] {
        append(&mut reason, &forge::hex(*byte));
    }
    ProcedureStep {
        card: None,
        ops: Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }]),
        ..ProcedureStep::new(StepEnd::Wait)
    }
}

#[must_use]
pub fn before_context(words: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(words, CONTEXT_OPENING).unwrap_or(words.len());
    words.get(..end).expect("context starts within words")
}

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the current change without a closure")]
pub fn change_hold_step(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    why: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
) -> ProcedureStep {
    let retained = retained_change_account(forge, task, why);
    // The hold keeps the delegate's account; its inbox notice has its own bound.
    if (why == forge_change::Cause::Failed || why == forge_change::Cause::CloseRefused)
        && let Some((category, words)) = producer_failure_words(forge, task)
    {
        return hold_decision(forge, connector, env, task, category, Box::from(retained.unwrap_or(words)));
    }
    let check_hold = match forge.change(task) {
        Some(forge::ChangeRow { follow_check: Some(check), .. }) => check.held.as_deref(),
        Some(_) | None => None,
    };
    let account = if let Some(words) = retained {
        Some(Box::from(words))
    } else if why == forge_change::Cause::Repairs
        && let Some(row) = forge.change(task)
    {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        append(&mut words, b"its repairs are spent: ");
        append(&mut words, &decimal(u64::from(row.change.repairs)));
        append(&mut words, b" of ");
        append(&mut words, &decimal(u64::from(env.limits.forge.change_policy.repairs)));
        append(&mut words, b" taken");
        Some(words.into_boxed())
    } else if why == forge_change::Cause::Failed
        && let Some(words) = check_hold
    {
        Some(Box::from(words))
    } else if why == forge_change::Cause::Questions {
        let questions = match forge.change(task) {
            Some(row) => Some(&row.questions),
            None => None,
        };
        Some(forge::hold_account::questions_account(questions, env.limits.forge.change_policy.questions))
    } else if let forge_change::Cause::Authority(cause) = why {
        Some(forge_change::authority_account(cause))
    } else {
        forge::hold_account::account(forge, &env.limits.forge, task, why, evidence)
    };
    let message = if let forge_change::Cause::Authority(cause) = why {
        authority_hold_message(forge, env, task, cause)
    } else if why == forge_change::Cause::Failed {
        review_failure_message(forge, env, task)
    } else {
        None
    };
    let change_hold = why;
    let updates = why == forge_change::Cause::Updates;
    let why = forge::hold_account::task_hold_kind(why);
    let effect = if (updates || why == tasks::Hold::EffectFailed)
        && let Some(row) = forge.change(task)
        && (updates || row.effect == forge_change::EffectResult::Failed)
        && let Some(effect) = &row.effect_account
        && !effect.words.is_empty()
    {
        Some(effect)
    } else {
        None
    };
    let (entry, words) = if let Some(words) = account
        && !words.is_empty()
    {
        let entry = if let (Some(saved), Some(effect)) = (retained, effect)
            && saved == effect.words.as_ref()
        {
            Some(effect.entry)
        } else {
            None
        };
        (entry, words)
    } else if let Some(effect) = effect {
        (Some(effect.entry), effect.words.clone())
    } else if let Some(Op::Message { words, .. }) = &message
        && !words.is_empty()
    {
        (None, words.clone())
    } else {
        (None, forge::hold_account::fallback(forge, &env.limits.forge, task, change_hold))
    };
    let end = StepEnd::HoldFrom { why, source: Box::new(hold_source(connector, entry, words)) };
    let mut decision = ProcedureStep::new(end);
    if let Some(message) = message {
        decision.ops = Box::new([message]);
    }
    decision
}

#[must_use]
pub fn hold_source(connector: u16, entry: Option<u64>, words: Box<[u8]>) -> tasks::HoldSource {
    tasks::HoldSource::Account { connector, entry, words }
}

#[must_use]
pub fn hold_decision(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    why: tasks::Hold,
    words: Box<[u8]>,
) -> ProcedureStep {
    let mut decision =
        ProcedureStep::new(StepEnd::HoldFrom { why, source: Box::new(hold_source(connector, None, words.clone())) });
    if let Some(row) = forge.procedure_context(task)
        && let tasks::Party::Task(target) = row.requester
    {
        decision.ops = Box::new([Op::Message {
            task: target,
            kind: tasks::MessageKind::Words,
            words: forge::text::fit(
                &words,
                usize::try_from(env.limits.tasks.message_bytes).expect("bounded message"),
                b"...",
            ),
        }]);
    }
    decision
}

#[expect(clippy::too_many_lines, reason = "each change delegate keeps its executor, spec and contract together")]
#[must_use]
pub fn change_delegate(
    forge: &forge::Domain,
    config: DelegateConfig,
    questions: Option<&forge_change::Questions>,
    env: &Env<Limits>,
    task: u64,
    kind: forge_change::Delegate,
    catch_up_head: Option<skein_forge::api::Commit>,
) -> Option<Delegate> {
    let row = forge.change(task)?;
    let run = forge.task_context(task)?;
    let context = delegation(run);
    if kind == forge_change::Delegate::Produce
        && let Some(encoded) = forge::routing::written_parameter(&run.spec.parameters)
    {
        let bound = config.write_kind?;
        return temper_engine_domain_translate::change_delegate::write_delegate(
            encoded,
            JobRoom { spec: bound.spec, result: bound.result, deadline: bound.deadline },
            &context,
        );
    }
    if let forge_change::Delegate::Land { tip, upstream } = kind {
        let name = forge::branch_name(row.repository, &row.base);
        let holder = crate::workspace::workspace_holder(forge, config.forge_connector, &env.limits, &name)?;
        let mut ancestor = holder == task;
        for entry in &run.lineage {
            ancestor |= entry.task == holder;
        }
        if !ancestor {
            return None;
        }
        let bound = config.land_kind?;
        let request = temper_engine_domain_translate::prepare::land_request(forge, row, tip, upstream)?;
        return Some(hook_delegate(
            forge::LAND_KIND,
            forge::jobs::land(bound.spec, &request)?,
            bound.result,
            bound.deadline,
            close_authority(&context),
        ));
    }
    if kind == forge_change::Delegate::Finish {
        let bound = config.finish_kind?;
        let (hook, push) = match &row.copy_update {
            Some(update) => (update.hook, true),
            None => (true, false),
        };
        return Some(hook_delegate(
            forge::FINISH_KIND,
            forge::jobs::finish(bound.spec, bound.result, hook, push)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(env.limits.forge.hook_ceiling_seconds())),
            close_authority(&context),
        ));
    }
    let mut authority = if kind == forge_change::Delegate::Close {
        close_authority(&context)
    } else {
        child_authority(&context, config.budgets)?
    };
    // Only producing, repairs and resolutions may ask.
    authority.tools.0 &= !config.tool_families.settings;
    let asking = match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. } => row.questions.route != forge_change::Route::None,
        forge_change::Delegate::Gate { .. }
        | forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Land { .. }
        | forge_change::Delegate::Finish => false,
    };
    if !asking {
        authority.tools.0 &= !config.tool_families.message.0;
    }
    if let forge_change::Delegate::Merge { base, from } = kind {
        let bound = config.merge_kind?;
        let repository = forge.repository(row.repository)?;
        let head = from.or(catch_up_head)?;
        return Some(hook_delegate(
            forge::MERGE_KIND,
            forge::jobs::merge(&repository.name, &head, &base, bound.spec)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(env.limits.forge.hook_ceiling_seconds())),
            authority,
        ));
    }
    if kind == forge_change::Delegate::Close {
        let bound = config.close_kind?;
        let repository = forge.repository(row.repository)?;
        return Some(hook_delegate(
            forge::CLOSE_KIND,
            forge::jobs::close(&repository.name, row.close.as_deref()?, bound.spec)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(env.limits.forge.hook_ceiling_seconds())),
            authority,
        ));
    }
    if let forge_change::Delegate::Head { .. } = kind {
        let bound = config.head_kind?;
        return Some(hook_delegate(
            forge::HEAD_KIND,
            forge::jobs::head(row.goal?, &row.source_head?, &row.prepared_base?, bound.spec)?,
            bound.result,
            bound.deadline,
            authority,
        ));
    }
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    parameters
        .push(tasks::Parameter::Resource {
            name: 1,
            connector: config.forge_connector,
            resource: forge::tag(row.repository.forge, row.repository.repository),
        })
        .ok()?;
    let (base, branch) = if let forge_change::Delegate::Gate { .. } = kind
        && let forge_change::State::Judging { target, .. } = &row.change.state
    {
        (target.base.clone(), target.branch.clone())
    } else {
        let branch = match kind {
            forge_change::Delegate::Repair(_) | forge_change::Delegate::Resolve { .. } => row.writing_branch(),
            forge_change::Delegate::Produce
            | forge_change::Delegate::Gate { .. }
            | forge_change::Delegate::Merge { .. }
            | forge_change::Delegate::Close
            | forge_change::Delegate::Head { .. }
            | forge_change::Delegate::Land { .. }
            | forge_change::Delegate::Finish => &row.branch,
        };
        (row.base.clone(), branch.into())
    };
    parameters.push(tasks::Parameter::Bytes { name: 2, value: base }).ok()?;
    parameters.push(tasks::Parameter::Bytes { name: 3, value: branch }).ok()?;
    let failure = match &kind {
        forge_change::Delegate::Repair(why) => forge.landing_failure(task, why),
        forge_change::Delegate::Produce
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Land { .. }
        | forge_change::Delegate::Finish
        | forge_change::Delegate::Gate { .. }
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Merge { .. } => None,
    };
    let choices: Box<[tasks::Verdict]> = if let forge_change::Delegate::Repair(why) = &kind
        && repair_flake(why, failure.as_ref())
    {
        Box::from([tasks::Verdict {
            code: forge::REPAIR_FLAKE,
            words: env.limits.tasks.result_bytes,
            followups: 0,
            fields: Box::new([]),
        }])
    } else if let forge_change::Delegate::Repair(why) = &kind
        && repair_no_test(why, failure.as_ref())
    {
        Box::from([tasks::Verdict {
            code: forge::REPAIR_NO_TEST,
            words: env.limits.tasks.result_bytes,
            followups: 0,
            fields: Box::new([]),
        }])
    } else {
        Box::new([])
    };
    let change_contract = tasks::Contract::Change {
        connector: config.forge_connector,
        kind: PRODUCING_CHANGE_KIND,
        words: env.limits.tasks.result_bytes,
        choices,
    };
    let (executor, contract, llm, charter_scope) = match kind {
        forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Land { .. }
        | forge_change::Delegate::Finish => {
            return None;
        }
        forge_change::Delegate::Produce | forge_change::Delegate::Repair(_) => (
            tasks::Executor::Agent { charter: row.producing_charter },
            change_contract,
            row.producing_llm.clone(),
            tasks::CharterScope::Project,
        ),
        forge_change::Delegate::Resolve { base } => {
            parameters.push(tasks::Parameter::Bytes { name: 6, value: commit_text(&base) }).ok()?;
            (
                tasks::Executor::Agent { charter: row.producing_charter },
                change_contract,
                row.producing_llm.clone(),
                tasks::CharterScope::Project,
            )
        }
        forge_change::Delegate::Gate { number, head } => {
            parameters.push(tasks::Parameter::Number { name: 7, value: number }).ok()?;
            parameters.push(tasks::Parameter::Bytes { name: 8, value: commit_text(&head) }).ok()?;
            if let Some(base) = forge.review_base(row, head) {
                parameters
                    .push(tasks::Parameter::Bytes { name: REVIEW_BASE_PARAMETER, value: commit_text(&base) })
                    .ok()?;
            }
            let mut found = None;
            for gate in &row.change.gates {
                if gate.number == number {
                    found = Some(*gate);
                }
            }
            let gate = found?;
            crate::change::gate_authority(
                config.forge_connector,
                config.tool_families.read,
                env,
                &mut authority,
                gate.kind,
            )?;
            (
                gate_executor(row, gate.kind),
                tasks::Contract::Verdict {
                    choices: Box::new([
                        tasks::Verdict {
                            code: 1,
                            words: env.limits.tasks.result_bytes,
                            followups: 0,
                            fields: Box::new([]),
                        },
                        tasks::Verdict {
                            code: CHANGE_CODE,
                            words: env.limits.tasks.result_bytes,
                            followups: 0,
                            fields: Box::new([]),
                        },
                    ]),
                },
                match gate.kind {
                    forge_change::GateKind::Agent => review_llm(row, number).cloned(),
                    forge_change::GateKind::Check => row.producing_llm.clone(),
                    forge_change::GateKind::Follow => unreachable!("the forge dispatches a follow check"),
                    forge_change::GateKind::Person => None,
                },
                if gate.kind == forge_change::GateKind::Agent {
                    tasks::CharterScope::Deployment
                } else {
                    tasks::CharterScope::Project
                },
            )
        }
    };
    let (executor, charter_scope, charter) = match temper_engine_domain_ways::work::change::delegate(row, kind.clone())
    {
        Some((executor, scope, reference)) => (executor, scope, reference),
        None => (executor, charter_scope, None),
    };
    let change = forge.task_context(task)?;
    let words = delegate_words(
        row,
        &kind,
        (change.revisions.spec, &change.spec.words, change.requester),
        questions.unwrap_or(&row.questions),
        failure.as_ref(),
        (parameters.as_slice(), env.limits.tasks.spec_bytes),
        forge.review_touched(row),
    )?;
    Some(Delegate {
        wake_mark: false,
        charter,
        recipe: None,
        recipes: None,
        charter_scope,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
        executor,
        spec: tasks::Spec { job: None, asks: false, words, parameters: parameters.into_boxed(), inputs: Box::new([]) },
        contract,
        authority,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm,
    })
}

fn hook_delegate(
    kind: u32,
    spec: Box<[u8]>,
    result: u32,
    deadline: skein_lib::Duration,
    authority: tasks::Authority,
) -> Delegate {
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes: spec, deadline, worker: None })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: result },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    }
}

/// Procedure delegation takes its ceilings and accounting from its offered context.
#[must_use]
pub fn delegation(row: &jig_domain_contract::ops::RunContext) -> procedures::DelegationContext {
    procedures::DelegationContext {
        project: row.project,
        requester: row.requester,
        deciding: false,
        authority: row.authority.clone(),
        numbers: row.numbers,
        tasks_left: row.tasks_left,
    }
}

/// The jobs and tool families that the change may delegate to.
#[derive(Clone, Copy, Debug)]
pub struct DelegateConfig {
    pub budgets: Budgets,
    pub finish_kind: Option<JobBound>,
    pub land_kind: Option<JobBound>,
    pub merge_kind: Option<JobBound>,
    pub close_kind: Option<JobBound>,
    pub head_kind: Option<JobBound>,
    pub write_kind: Option<JobBound>,
    pub tool_families: jig_domain_contract::settings::ToolFamilies,
    pub forge_connector: u16,
}

/// The durable terminal of a delegate, read on release or heard after the inbox fence.
#[must_use]
pub fn recovered_result(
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
        review_verdict: if let forge_change::Delegate::Gate { .. } = kind
            && let tasks::Ending::Done(tasks::TaskResult::Verdict { code: 1 | 2, .. }) = ending
        {
            true
        } else {
            false
        },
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
            tasks::TaskResult::Change { words, .. } | tasks::TaskResult::Report { words, .. } => {
                (Passed, false, false, false, false, false, words.clone())
            }
            tasks::TaskResult::Verdict { code: 1, words, .. } => (
                Passed,
                false,
                forge::routing::repair_verdict(kind, forge::REPAIR_FLAKE),
                false,
                false,
                false,
                words.clone(),
            ),
            tasks::TaskResult::Verdict { code: forge::REPAIR_NO_TEST, words, .. }
                if forge::routing::repair_verdict(kind, forge::REPAIR_NO_TEST) =>
            {
                (Passed, false, false, true, false, false, words.clone())
            }
            tasks::TaskResult::Verdict { words, .. } => (Failed, false, false, false, false, false, words.clone()),
            tasks::TaskResult::NoChange { words, .. } => (Passed, true, false, false, false, false, words.clone()),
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
mod authority_tests;
#[cfg(test)]
mod landing_words;

#[cfg(test)]
mod recovered_tests {
    use super::*;

    #[test]
    fn a_recovered_repair_flake_keeps_its_words_and_is_not_a_failure() {
        let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
            raised: Box::new([]),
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
            raised: Box::new([]),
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

    /// A gate's answer is its verdict: one passes it, any other code fails it, whoever judges.
    #[test]
    fn a_gate_verdict_passes_on_one_and_fails_on_another_code() {
        for (code, status) in [(1, forge_change::Status::Passed), (2, forge_change::Status::Failed)] {
            let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code,
                fields: Box::new([]),
                words: b"Reviewed the change".as_slice().into(),
            });
            let (got, no_change, flake, no_test, failed, cancelled, words) =
                terminal(&ending, &forge_change::Delegate::Gate { number: 1, head: [0; 32] });
            assert_eq!(got, status, "code {code}");
            assert!(!(no_change || flake || no_test || failed || cancelled), "a verdict is no fault");
            assert_eq!(words.as_ref(), b"Reviewed the change");
        }
    }

    /// Each kind of gate is put to its own judge: the review charter, the producer's charter, or the people
    /// holding the project's approval role.
    #[test]
    fn each_gate_kind_is_put_to_its_own_judge() {
        let mut row = temper_engine_step_kit::change_row::change_row(Some(7));
        row.review_charter = 11;
        row.producing_charter = 12;
        for (kind, expected) in [
            (forge_change::GateKind::Agent, tasks::Executor::Agent { charter: 11 }),
            (forge_change::GateKind::Check, tasks::Executor::Agent { charter: 12 }),
            (forge_change::GateKind::Person, tasks::Executor::Person(tasks::PersonAddress::Role(1))),
        ] {
            assert_eq!(gate_executor(&row, kind), expected, "{kind:?}");
        }
    }

    #[test]
    fn a_recovered_negative_verdict_is_still_negative() {
        let ending = tasks::Ending::Done(tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::new([]),
            words: b"Needs a repair".as_slice().into(),
        });
        assert_eq!(
            terminal(&ending, &forge_change::Delegate::Gate { number: 1, head: [0; 32] }),
            (forge_change::Status::Failed, false, false, false, false, false, b"Needs a repair".as_slice().into())
        );
        let event = recovered_result(7, 8, &forge_change::Delegate::Gate { number: 1, head: [0; 32] }, &ending, None);
        let forge::Event::DelegateResult { review_verdict, failed, status, .. } = event else {
            unreachable!("recovery delivers a terminal")
        };
        assert_eq!((review_verdict, failed, status), (true, false, forge_change::Status::Failed));
    }
}
