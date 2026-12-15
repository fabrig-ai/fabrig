//! Fenced run preparation, claims, activation terminals and holds
//! (domain/tasks/lifecycle.md, section 2, and domain/tasks/lifecycle-holds.md, section 1, and domain/tasks/lifecycle.md, section 7, and domain/tasks/lifecycle-endings.md, section 1). Root supplies run
//! events; tasks checks lifecycle/result shape and emits bounded state changes.
//! Priced inputs use combined accounting admission; exact replay is root-owned.
pub(crate) mod ends;

use crate::domain::{Domain, entrance, fact, publish, record, refused, task_mut};
use crate::{
    Accepted, Active, Class, Closing, Contract, End, Ending, Fact, Hold, InvalidResult, Limits, Phase, Refusal,
    Request, SavedResource, Stage, TaskResult, Tries, Was,
};
use alloc::boxed::Box;
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn saved_within(saved: Option<&[SavedResource]>, limits: &Limits) -> bool {
    let Some(resources) = saved else { return true };
    if resources.len() > skein_lib::length::usize_of(limits.saved_resources) {
        return false;
    }
    let mut previous = None;
    for resource in resources {
        if resource.path.is_empty() || resource.path.len() > skein_lib::length::usize_of(limits.authority_segments) {
            return false;
        }
        let mut bytes = 0usize;
        for segment in &resource.path {
            let Some(sum) = bytes.checked_add(segment.len()) else { return false };
            bytes = sum;
        }
        if bytes > skein_lib::length::usize_of(limits.authority_bytes) {
            return false;
        }
        if let Some(before) = previous
            && before >= resource
        {
            return false;
        }
        previous = Some(resource);
    }
    true
}

pub(crate) fn prepare(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, number: u64, out: &mut Queue<Request>) {
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    let kept = ends::kept(domain, number);
    let moves = domain.task(number).expect("entrance names task").flags.conversation && domain.may_move(number);
    let newest = domain.newest();
    let task = task_mut(domain, number).expect("entrance names task");
    match task.record.executor() {
        crate::Executor::Agent { .. } | crate::Executor::Job { .. } => {}
        crate::Executor::Procedure { .. } | crate::Executor::Person(_) => {
            return refused(to, Some(number), Refusal::Executor, out);
        }
    }
    if task.record.phase != Phase::Active(Active::Due) || kept.blocks_claims() {
        return refused(to, Some(number), Refusal::State, out);
    }
    if moves && task.record.settings.task != newest {
        crate::settings_moves::advance(&mut task.record, newest, env, out);
    }
    task.record.settings.run = Some(task.record.settings.task);
    task.record.phase = Phase::Active(Active::Preparing);
    publish(domain, env, number, out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) struct Claiming {
    pub(crate) sources: Option<crate::ClaimSources>,
    pub(crate) session_end: Option<crate::SessionEnd>,
    pub(crate) reasons: crate::Reasons,
    pub(crate) offered: crate::Reasons,
    pub(crate) number: u64,
    pub(crate) attempt: u64,
    pub(crate) resumed: bool,
    pub(crate) fresh: Option<crate::Fresh>,
    pub(crate) budget: u64,
    pub(crate) account: Option<u32>,
    pub(crate) writes: Box<[crate::Name]>,
}

pub(crate) fn claim(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, claiming: Claiming, out: &mut Queue<Request>) {
    let Claiming { number, attempt, budget, account, ref writes, .. } = claiming;
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    let task = record(domain, number).expect("entrance names task");
    if attempt <= task.attempt {
        return refused(to, Some(number), Refusal::Attempt, out);
    }
    if task.phase != Phase::Active(Active::Preparing) || ends::kept(domain, number).blocks_claims() {
        return refused(to, Some(number), Refusal::State, out);
    }
    let fits = match task.executor() {
        crate::Executor::Job { .. } => {
            if account.is_some() {
                return refused(to, Some(number), Refusal::Executor, out);
            }
            budget == 0
        }
        crate::Executor::Agent { .. } => {
            let Some(numbers) = crate::closer::claim_numbers(domain, number) else {
                return refused(to, Some(number), Refusal::Funding, out);
            };
            budget != 0 && crate::funders::can_add(domain, numbers, budget)
        }
        crate::Executor::Procedure { .. } | crate::Executor::Person(_) => {
            return refused(to, Some(number), Refusal::Executor, out);
        }
    };
    if !fits {
        return refused(to, Some(number), Refusal::Funding, out);
    }
    match crate::writers::claim(domain, &env.limits, number, attempt, writes, out) {
        Ok(()) => {}
        Err(crate::writers::ClaimRefusal::Waiting(resource)) => {
            return out.push(Request::WriterWaiting { reply_to: to, task: Some(number), resource });
        }
        Err(crate::writers::ClaimRefusal::Full(capacity)) => {
            return crate::capacity::refuse(domain, env, to, Some(number), Refusal::Holds, capacity, out);
        }
        Err(crate::writers::ClaimRefusal::Invalid(_)) => return refused(to, Some(number), Refusal::Holds, out),
    }
    crate::closer::yield_for_run(domain, env, number, out);
    finish_claim(domain, env, to, claiming, out);
}

fn finish_claim(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, claiming: Claiming, out: &mut Queue<Request>) {
    let Claiming {
        number,
        attempt,
        resumed,
        fresh,
        budget,
        account,
        reasons,
        offered,
        session_end,
        sources,
        writes: _,
    } = claiming;
    let task = task_mut(domain, number).expect("entrance names task");
    task.record.numbers.reserved = task.record.numbers.reserved.checked_add(budget).expect("available budget");
    if task.record.flags.ended_by == crate::EndedBy::Standing {
        if !task.record.run().expect("claim admits only hosted tasks").activation_open
            && crate::talk_state(task.record.talk(), task.record.session(), env.wall) == crate::TalkState::Lapsed
        {
            crate::session::leave(&mut task.record, env.wall, true, out);
        }
        if let Some(end) = session_end {
            crate::session::end(&mut task.record, env.wall, end, out);
        }
        if task.record.session().is_none() {
            let agent = task.record.agent_mut().expect("a standing task has an agent");
            agent.session = Some(crate::Session { first: attempt, reasons, last: env.wall });
            agent.run.tries = Tries::NONE;
        }
    }
    let run = task.record.run_mut().expect("claim admits only hosted tasks");
    run.activation_open = true;
    run.reasons = reasons;
    run.offered = offered;
    run.run_since = None;
    run.retry_notice = None;
    run.invalid_result = None;
    task.record.attempt = attempt;
    if let Some(agent) = task.record.agent_mut() {
        agent.run_reserved = budget;
        agent.run_spent = 0;
        if let Some(account) = account {
            agent.kept_account = Some(account);
        }
        agent.turn = 0;
        agent.refused = Box::new([]);
    }
    task.record.phase = Phase::Active(Active::Claimed { attempt });
    let why = task.record.due_reason;
    crate::activity::append(&mut task.record, env.wall, crate::Line::RunBegan { attempt, why, resumed, fresh }, out);
    crate::domain::publish_claim(domain, env, number, sources, out);
    fact(domain, Fact::Claimed { task: number, attempt });
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn started(domain: &mut Domain, env: &Env<Limits>, number: u64, attempt: u64, out: &mut Queue<Request>) {
    if !domain.ready() {
        return;
    }
    if let Some(task) = task_mut(domain, number)
        && task.record.phase == Phase::Active(Active::Claimed { attempt })
        && let Some(run) = task.record.run_mut()
    {
        run.run_since = Some(env.wall);
        task.record.phase = Phase::Active(Active::Running { attempt });
        crate::timeline::started(&mut task.record, env.wall, out);
        publish(domain, env, number, out);
    }
}

/// The claimed attempt whose answer this phase has not heard.
#[must_use]
pub fn run_attempt(phase: &Phase) -> Option<u64> {
    match phase {
        Phase::Active(Active::Claimed { attempt } | Active::Running { attempt })
        | Phase::Closing(Closing { stage: Stage::Run { attempt }, .. })
        | Phase::Held {
            was:
                Was::Active(Active::Claimed { attempt } | Active::Running { attempt })
                | Was::Closing(Closing { stage: Stage::Run { attempt }, .. }),
            ..
        } => Some(*attempt),
        Phase::Waiting
        | Phase::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. })
        | Phase::Closing(Closing {
            stage: Stage::Delegates | Stage::Effects | Stage::Releases | Stage::Settled, ..
        })
        | Phase::Held {
            was:
                Was::Waiting
                | Was::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. })
                | Was::Closing(Closing {
                    stage: Stage::Delegates | Stage::Effects | Stage::Releases | Stage::Settled, ..
                }),
            ..
        }
        | Phase::Ended(_) => None,
    }
}

pub(crate) fn valid_result(contract: &Contract, result: &TaskResult, limits: &Limits) -> bool {
    invalid_result(contract, result, limits).is_none()
}

pub(crate) fn invalid_result(contract: &Contract, result: &TaskResult, limits: &Limits) -> Option<InvalidResult> {
    let invalid = invalid_result_form(contract, result, limits);
    let raised = result.raised();
    if invalid.is_none() && !raised.is_empty() && !raised_fits(raised, raised_bound(contract, result), limits) {
        return Some(InvalidResult::Words);
    }
    invalid
}

pub(crate) fn raised_bound(contract: &Contract, result: &TaskResult) -> u32 {
    match contract {
        Contract::Change { words, choices, .. } => match result {
            TaskResult::Verdict { code, .. } => choice_words(choices, *code),
            TaskResult::Change { .. } | TaskResult::NoChange { .. } => *words,
            TaskResult::Job { .. }
            | TaskResult::Approved { .. }
            | TaskResult::Report { .. }
            | TaskResult::Failure { .. } => 0,
        },
        Contract::Verdict { choices } => match result {
            TaskResult::Verdict { code, .. } => choice_words(choices, *code),
            TaskResult::Job { .. }
            | TaskResult::Approved { .. }
            | TaskResult::Report { .. }
            | TaskResult::Change { .. }
            | TaskResult::NoChange { .. }
            | TaskResult::Failure { .. } => 0,
        },
        Contract::Report { words } => *words,
        Contract::Job { .. } | Contract::Approval { .. } => 0,
    }
}

fn choice_words(choices: &[crate::Verdict], code: u32) -> u32 {
    for choice in choices {
        if choice.code == code {
            return choice.words;
        }
    }
    0
}

fn invalid_result_form(contract: &Contract, result: &TaskResult, limits: &Limits) -> Option<InvalidResult> {
    match result {
        TaskResult::Job { bytes } => match contract {
            Contract::Job { bytes: bound } => {
                if bytes.len() <= skein_lib::length::usize_of(*bound) {
                    None
                } else {
                    Some(InvalidResult::Words)
                }
            }
            Contract::Approval { .. }
            | Contract::Report { .. }
            | Contract::Verdict { .. }
            | Contract::Change { .. } => Some(InvalidResult::Form),
        },
        TaskResult::NoChange { words, .. } => invalid_no_change(contract, words, limits),
        TaskResult::Approved { .. } => invalid_approval(contract, result, limits),
        TaskResult::Failure { reason } => match contract {
            Contract::Job { .. }
            | Contract::Approval { .. }
            | Contract::Report { .. }
            | Contract::Verdict { .. }
            | Contract::Change { .. } => {
                if reason.len() <= skein_lib::length::usize_of(limits.result_bytes) {
                    None
                } else {
                    Some(InvalidResult::Words)
                }
            }
        },
        TaskResult::Report { words, .. } => match contract {
            Contract::Report { words: limit } => {
                if words.len() <= skein_lib::length::usize_of(*limit) {
                    None
                } else {
                    Some(InvalidResult::Words)
                }
            }
            Contract::Job { .. } | Contract::Approval { .. } | Contract::Verdict { .. } | Contract::Change { .. } => {
                Some(InvalidResult::Form)
            }
        },
        TaskResult::Verdict { code, words, fields, .. } => match contract {
            Contract::Change { choices, .. } if choices.is_empty() => Some(InvalidResult::Form),
            Contract::Verdict { choices } | Contract::Change { choices, .. } => {
                for choice in choices {
                    if choice.code == *code {
                        return if words.len() > skein_lib::length::usize_of(choice.words)
                            || result_bytes(result) > skein_lib::length::usize_of(limits.result_bytes)
                        {
                            Some(InvalidResult::Words)
                        } else if !crate::verdict::fields_valid(&choice.fields, fields) {
                            Some(InvalidResult::Form)
                        } else {
                            None
                        };
                    }
                }
                Some(InvalidResult::Verdict)
            }
            Contract::Job { .. } | Contract::Approval { .. } | Contract::Report { .. } => Some(InvalidResult::Form),
        },
        TaskResult::Change { connector, kind, title, words, .. } => {
            invalid_change(contract, *connector, *kind, &title.words, words, limits)
        }
    }
}

pub(crate) fn raised_fits(raised: &[u8], words: u32, limits: &Limits) -> bool {
    raised.len() <= skein_lib::length::usize_of(words.min(limits.result_bytes)) && skein_lib::bytes::is_utf8(raised)
}

fn invalid_no_change(contract: &Contract, words: &[u8], limits: &Limits) -> Option<InvalidResult> {
    match contract {
        Contract::Change { words: bound, .. } => {
            if words.len() <= skein_lib::length::usize_of((*bound).min(limits.result_bytes)) {
                None
            } else {
                Some(InvalidResult::Words)
            }
        }
        Contract::Job { .. } | Contract::Approval { .. } | Contract::Report { .. } | Contract::Verdict { .. } => {
            Some(InvalidResult::Form)
        }
    }
}

fn invalid_approval(contract: &Contract, result: &TaskResult, limits: &Limits) -> Option<InvalidResult> {
    match contract {
        Contract::Approval { state: expected, .. } => {
            if let TaskResult::Approved { state, .. } = result
                && state != expected
            {
                Some(InvalidResult::Form)
            } else if result_bytes(result) > skein_lib::length::usize_of(limits.result_bytes) {
                Some(InvalidResult::Words)
            } else {
                None
            }
        }
        Contract::Job { .. } | Contract::Report { .. } | Contract::Verdict { .. } | Contract::Change { .. } => {
            Some(InvalidResult::Form)
        }
    }
}

fn invalid_change(
    contract: &Contract,
    connector: u16,
    kind: u16,
    title: &[u8],
    words: &[u8],
    limits: &Limits,
) -> Option<InvalidResult> {
    match contract {
        Contract::Change { connector: expected_connector, kind: expected_kind, words: limit, .. } => {
            if connector != *expected_connector || kind != *expected_kind {
                Some(InvalidResult::Change)
            } else if title.len().max(words.len()) > skein_lib::length::usize_of(*limit)
                || title.len().max(words.len()) > skein_lib::length::usize_of(limits.result_bytes)
            {
                Some(InvalidResult::Words)
            } else {
                None
            }
        }
        Contract::Job { .. } | Contract::Approval { .. } | Contract::Report { .. } | Contract::Verdict { .. } => {
            Some(InvalidResult::Form)
        }
    }
}

/// Check the admitted verdict's follow-up allowance as well as its result words.
pub(crate) fn invalid_followups(
    contract: &Contract,
    result: &TaskResult,
    followups: &crate::ResultFollowups,
    limits: &Limits,
) -> Option<InvalidResult> {
    if let Some(reason) = invalid_result(contract, result, limits) {
        return Some(reason);
    }
    let batch = match followups {
        crate::ResultFollowups::Delegates(batch) => batch,
        crate::ResultFollowups::Proposal(proposal) => match &proposal.action {
            crate::ProposalAction::Batch(batch) => batch,
            crate::ProposalAction::Settings { .. }
            | crate::ProposalAction::Effect { .. }
            | crate::ProposalAction::ProcedureEffect { .. }
            | crate::ProposalAction::Amend { .. }
            | crate::ProposalAction::Widen { .. }
            | crate::ProposalAction::Release { .. }
            | crate::ProposalAction::ReleasePlaced { .. } => {
                return Some(InvalidResult::Form);
            }
        },
    };
    if !crate::batch::within(limits, batch) {
        return Some(InvalidResult::Followups);
    }
    let count = batch.len();
    match (contract, result) {
        (Contract::Verdict { choices } | Contract::Change { choices, .. }, TaskResult::Verdict { code, .. }) => {
            for choice in choices {
                if choice.code == *code {
                    return if count > 0 && count <= skein_lib::length::usize_of(choice.followups) {
                        None
                    } else {
                        Some(InvalidResult::Followups)
                    };
                }
            }
            Some(InvalidResult::Verdict)
        }
        (
            Contract::Job { .. }
            | Contract::Approval { .. }
            | Contract::Report { .. }
            | Contract::Change { .. }
            | Contract::Verdict { .. },
            _,
        ) => Some(InvalidResult::Form),
    }
}

pub(crate) fn result_bytes(result: &TaskResult) -> usize {
    let words = match result {
        TaskResult::Job { bytes } => bytes.len(),
        TaskResult::Report { words, .. } | TaskResult::NoChange { words, .. } => words.len(),
        TaskResult::Change { title, words, .. } => title.words.len().max(words.len()),
        TaskResult::Verdict { words, fields, .. } => match crate::verdict::fields_bytes(fields) {
            Some(bytes) => bytes.saturating_add(words.len()),
            None => usize::MAX,
        },
        TaskResult::Approved { state, words } => state.len().saturating_add(match words {
            Some(words) => words.len(),
            None => 0,
        }),
        TaskResult::Failure { reason } => reason.len(),
    };
    words.max(result.raised().len())
}

/// Job terminals cannot park or ask the executor for another decision (jig/docs/design/domain/tasks/lifecycle.md, 3.1).
pub(crate) fn refuses_job_end(executor: crate::Executor, end: &End) -> bool {
    if !crate::batch::matches_job(executor) {
        return false;
    }
    match end {
        End::Parked | End::FinishedWithFollowups { .. } | End::Exceeded(_) => true,
        End::Finished { .. }
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => false,
    }
}

pub(crate) struct Ended {
    pub(crate) number: u64,
    pub(crate) attempt: u64,
    pub(crate) end: End,
    pub(crate) stopped: crate::RunStop,
    pub(crate) saved: Option<Box<[SavedResource]>>,
    pub(crate) park: bool,
    pub(crate) quiet_news_due: bool,
}

#[expect(clippy::too_many_lines, reason = "one terminal normalizes the result and settles its current attempt")]
pub(crate) fn activation(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, ended: Ended, out: &mut Queue<Request>) {
    let Ended { number, attempt, end, stopped, saved, park, quiet_news_due } = ended;
    let (end, reason) = match end {
        End::RefusedWithReason { reason } => {
            let reason = preparation_reason(&reason);
            let reason = if reason.is_empty() { None } else { Some(reason) };
            (End::Refused, reason)
        }
        End::FailedWithReason { class, reason } => {
            let reason = preparation_reason(&reason);
            let reason = if reason.is_empty() { None } else { Some(reason) };
            (End::Failed(class), reason)
        }
        end @ (End::Exceeded(_)
        | End::Finished { .. }
        | End::FinishedWithFollowups { .. }
        | End::Parked
        | End::Failed(_)
        | End::Refused
        | End::Suspended(_)
        | End::Recheck) => (end, None),
    };
    if !domain.ready() {
        return refused(to, Some(number), Refusal::NotReady, out);
    }
    let Some(old) = record(domain, number) else {
        return refused(to, Some(number), Refusal::Unknown, out);
    };
    let Some(run) = old.run() else {
        return refused(to, Some(number), Refusal::Attempt, out);
    };
    if run.last_answer == Some(attempt) {
        return out.push(Request::Acknowledged {
            reply_to: to,
            task: number,
            attempt,
            accepted: Accepted::Already,
            parked: false,
        });
    }
    if run_attempt(&old.phase) != Some(attempt) {
        return refused(to, Some(number), Refusal::Attempt, out);
    }
    if refuses_job_end(old.executor(), &end) {
        return refused(to, Some(number), Refusal::Executor, out);
    }
    if !saved_within(saved.as_deref(), &env.limits) {
        return refused(to, Some(number), Refusal::Contract, out);
    }
    let restarted = match &end {
        End::Suspended(suspended) => suspended.why == crate::SuspendWhy::Restarted,
        End::Exceeded(_)
        | End::Finished { .. }
        | End::FinishedWithFollowups { .. }
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Recheck => false,
    };
    let end = if restarted && run.restarted { End::Failed(Class::Lost) } else { end };
    let lost_writer = match &end {
        End::Failed(Class::Lost) => true,
        End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Exceeded(_)
        | End::Parked
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck
        | End::Finished { .. }
        | End::FinishedWithFollowups { .. } => false,
    };
    let held = match &old.phase {
        Phase::Held { why, source, .. } => Some((*why, source.clone())),
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
    };
    let closing = match &old.phase {
        Phase::Closing(closing) | Phase::Held { was: Was::Closing(closing), .. } => Some(closing.clone()),
        Phase::Waiting
        | Phase::Active(_)
        | Phase::Held { was: Was::Waiting | Was::Active(_), .. }
        | Phase::Ended(_) => None,
    };
    let executor = old.executor();
    let narrowed = run.narrowing;
    let previous_tries = run.tries;
    let kept = ends::kept(domain, number);
    let discarded = !narrowed && kept.discards(&end);
    let stood = if discarded && old.flags.ended_by == crate::EndedBy::Standing { ends::stood(&end) } else { None };
    let end = if narrowed || discarded { End::Parked } else { end };
    let result_followups = match &end {
        End::FinishedWithFollowups { .. } => true,
        End::Finished { .. }
        | End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => false,
    };
    let invalid = match &end {
        End::Finished { result, .. } => invalid_result(&old.contract, result, &env.limits),
        End::FinishedWithFollowups { result, followups } => {
            invalid_followups(&old.contract, result, followups, &env.limits)
        }
        End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => None,
    };
    let kept_park = invalid.is_none() && kept.run_parks(&end);
    let closer_park = invalid.is_none() && kept.parks_for_closer(&end);
    let parked = kept_park || closer_park;
    let mut parked_result = None;
    let mut cancel_parked_delegates = false;
    let end = match end {
        End::Finished { result, cancel_delegates } if closer_park => {
            parked_result = Some(result);
            cancel_parked_delegates = cancel_delegates;
            End::Parked
        }
        End::FinishedWithFollowups { result, .. } if closer_park => {
            parked_result = Some(result);
            End::Parked
        }
        End::Finished { result, cancel_delegates } => {
            if invalid.is_none() {
                End::Finished { result, cancel_delegates }
            } else {
                End::Failed(Class::Invalid)
            }
        }
        End::FinishedWithFollowups { result, .. } => {
            if invalid.is_none() {
                End::Finished { result, cancel_delegates: false }
            } else {
                End::Failed(Class::Invalid)
            }
        }
        End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => end,
    };
    let end = if parked { End::Parked } else { end };
    let refuses_live = match &end {
        End::Finished { cancel_delegates, .. } => !cancel_delegates && !result_followups,
        End::FinishedWithFollowups { .. } => unreachable!("follow-ups normalized"),
        End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => false,
    };
    if closing.is_none() && refuses_live && !old.delegates.is_empty() {
        return out
            .push(Request::Refused { reply_to: to, problem: crate::Problem::live_delegates(number, &old.delegates) });
    }
    let end_kind = if (narrowed && !old.llm_changed()) || closing.is_some() {
        crate::EndKind::Cancelled
    } else {
        match &end {
            End::Parked => crate::EndKind::Parked,
            End::Finished { .. } => crate::EndKind::Finished,
            End::Exceeded(_) => crate::EndKind::Failed { class: Class::Run, invalid_result: None, unreadable: None },
            End::FailedWithReason { class, .. } | End::Failed(class) => crate::EndKind::Failed {
                class: *class,
                invalid_result: invalid,
                unreadable: if *class == Class::Invalid && invalid.is_none() { reason.clone() } else { None },
            },
            End::Refused | End::RefusedWithReason { .. } | End::Recheck => crate::EndKind::Refused,
            End::Suspended(suspended) => crate::EndKind::Suspended { worker: suspended.worker, why: suspended.why },
            End::FinishedWithFollowups { .. } => unreachable!("follow-ups normalized"),
        }
    };
    let kind_parked = end_kind == crate::EndKind::Parked;
    let kind_refused = end_kind == crate::EndKind::Refused;
    let suspension = match &end {
        End::Suspended(suspended) => Some(crate::Suspension {
            worker: suspended.worker,
            since: env.wall,
            until: wall_after(env, suspended.window),
        }),
        End::Exceeded(_)
        | End::Finished { .. }
        | End::FinishedWithFollowups { .. }
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Recheck => None,
    };
    let terminal_parks = end == End::Parked;
    let activation_ended = match &end {
        End::Parked => !narrowed && !park && !kept.blocks_claims() && !kept.owes,
        End::Finished { .. } => true,
        End::Exceeded(_)
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => false,
        End::FinishedWithFollowups { .. } => unreachable!("follow-ups normalized"),
    };
    let next = if let Some(mut closing) = closing {
        closing.stage = Stage::Delegates;
        match &mut closing.ending {
            Ending::Cancelled { result: partial, .. } => match end {
                End::Finished { result, .. } => *partial = Some(result),
                End::FinishedWithFollowups { .. } => unreachable!("follow-ups normalized"),
                End::Exceeded(_)
                | End::Parked
                | End::Failed(_)
                | End::FailedWithReason { .. }
                | End::Refused
                | End::RefusedWithReason { .. }
                | End::Suspended(_)
                | End::Recheck => {}
            },
            Ending::Done(_) | Ending::Failed { .. } => {}
        }
        Phase::Closing(closing)
    } else {
        match end {
            End::Finished { result, cancel_delegates } => {
                if cancel_delegates {
                    crate::closing::cancel_delegates(domain, env, number, b"", out);
                }
                Phase::Closing(Closing {
                    stage: Stage::Delegates,
                    ending: crate::failed::ending(result, executor, &env.limits),
                })
            }
            End::FinishedWithFollowups { .. } => unreachable!("follow-ups normalized"),
            End::Parked => {
                let task = task_mut(domain, number).expect("terminal names live task");
                if park {
                    kept.amended(executor, Phase::Active(Active::Due))
                } else {
                    let standing = task.record.flags.ended_by == crate::EndedBy::Standing;
                    let run = task.record.run_mut().expect("terminal names a hosted task");
                    if !kept.owes && !closer_park && !standing {
                        run.tries = Tries::NONE;
                    }
                    run.refusals = 0;
                    if narrowed && !kept.blocks_claims() {
                        Phase::Active(Active::Due)
                    } else {
                        Phase::Active(Active::Idle)
                    }
                }
            }
            End::Exceeded(value) => exceeded(domain, number, value),
            End::FailedWithReason { class, .. } | End::Failed(class) => failure(domain, env, number, class, reason),
            End::Refused => pause(domain, env, number, reason),
            End::RefusedWithReason { reason } => pause(domain, env, number, Some(reason)),
            End::Suspended(_) | End::Recheck => {
                if kept.blocks_claims() {
                    Phase::Active(Active::Idle)
                } else {
                    Phase::Active(Active::Due)
                }
            }
        }
    };
    let next = if parked && kept.owes {
        let task = task_mut(domain, number).expect("owing task live");
        let run = task.record.run_mut().expect("terminal names a hosted task");
        crate::failures::add_try(&mut run.tries, Class::Run);
        let times = run.tries.of(Class::Run);
        if times > env.limits.retries.run.retries {
            Phase::Closing(Closing {
                stage: Stage::Delegates,
                ending: Ending::Failed { reason: crate::failed::question_owed(&env.limits) },
            })
        } else {
            next
        }
    } else {
        next
    };
    let task = task_mut(domain, number).expect("terminal names live task");
    let run = task.record.run_mut().expect("terminal names a hosted task");
    run.restarted = restarted && suspension.is_some();
    run.suspension = suspension;
    run.invalid_result = invalid;
    if activation_ended {
        run.activation_open = false;
        run.reasons = crate::Reasons::EMPTY;
    }
    run.last_answer = Some(attempt);
    run.narrowing = false;
    if let Some(open) = &mut run.open_attempt {
        open.end = Some(end_kind.clone());
    }
    if let Some(tags) = saved {
        run.saved = tags;
    }
    let (reserved, spent) = match task.record.agent_mut() {
        Some(agent) => {
            let reserved = agent.run_reserved;
            agent.run_reserved = 0;
            agent.llm_changed = false;
            (reserved, agent.run_spent)
        }
        None => (0, 0),
    };
    task.record.numbers.reserved = task.record.numbers.reserved.checked_sub(reserved).expect("run held");
    let (bound, cut) = stopped.into_parts();
    crate::activity::append(
        &mut task.record,
        env.wall,
        crate::Line::RunEnded { attempt, end: end_kind, spent, bound, cut },
        out,
    );
    if let Some(words) = stood {
        crate::activity::append(&mut task.record, env.wall, crate::Line::Stood { attempt, words }, out);
    }
    if kept_park && !kept.owes {
        let pending = task.record.waiting_on.clone();
        crate::activity::append(
            &mut task.record,
            env.wall,
            crate::Line::Kept { attempt, pending, question: kept.question },
            out,
        );
    }
    if terminal_parks && activation_ended && crate::session::work_closed(&task.record) {
        crate::session::end(&mut task.record, env.wall, crate::SessionEnd::Closed, out);
    }
    if let Some(result) = parked_result {
        task.record.agent_mut().expect("a closer-ended run has an agent").parked_result = Some(result);
    }
    task.record.phase = match held {
        Some((why, source)) => Phase::Held { was: was(next), why, source },
        None => next,
    };
    let mut defer_wake = false;
    if terminal_parks
        && task.record.phase == Phase::Active(Active::Idle)
        && let Some(agent) = task.record.agent_mut()
    {
        agent.news_wait = Some(match task.quiet_wake.take() {
            Some(wait) if !park => {
                defer_wake = quiet_news_due;
                crate::NewsWait { since: wait.since, quiet_wakes: wait.quiet_wakes.saturating_add(1) }
            }
            Some(_) | None => crate::NewsWait { since: env.wall, quiet_wakes: 0 },
        });
    }
    if cancel_parked_delegates {
        crate::closing::cancel_delegates(domain, env, number, b"", out);
    }
    crate::writers::answered(domain, env, number, attempt, lost_writer, out);
    if (discarded || parked || !kept.finishes_alone() && kind_parked)
        && let Some(grace) = record(domain, number).expect("answered task live").grace.clone()
    {
        crate::closing::cancel_tree(domain, env, number, grace.by, &grace.reason, out);
    }
    crate::standing::after_run(domain, env, number, out);
    // An owed-question notice takes the park before unread words can prepare a run.
    if !park && !defer_wake && (!parked || !kept.owes) {
        crate::wake::after_run(domain, env, number, out);
    }
    let question_park = kind_parked && !narrowed && !park && !defer_wake;
    let early = question_park && crate::stuck::park(domain, env, number);
    let (non_question, message) = if terminal_parks {
        crate::questions::holdings::pace::after_park(domain, env, number, question_park, early, out)
    } else {
        (false, false)
    };
    if non_question && !kept.owes {
        task_mut(domain, number)
            .expect("reminded holder live")
            .record
            .run_mut()
            .expect("terminal names a hosted task")
            .tries = previous_tries;
    }
    let row = record(domain, number).expect("answered task live");
    let rule = if crate::closer::named(row) { NothingAwaitedFor::Closer } else { NothingAwaitedFor::Notice };
    let nothing_awaited = question_park && !message && nothing_awaited(domain, row, rule);
    if nothing_awaited {
        task_mut(domain, number)
            .expect("idle task live")
            .record
            .run_mut()
            .expect("terminal names a hosted task")
            .tries = previous_tries;
    }
    crate::closer::take_available(domain, env, number, out);
    publish(domain, env, number, out);
    if nothing_awaited && record(domain, number).expect("idle task live").phase == Phase::Active(Active::Idle) {
        match rule {
            NothingAwaitedFor::Closer => crate::closer::ask(domain, number, out),
            NothingAwaitedFor::Notice => out.push(Request::NothingAwaitedDue { task: number }),
        }
    }
    if parked && kept.owes && record(domain, number).expect("owing task live").phase == Phase::Active(Active::Idle) {
        out.push(Request::QuestionOwedDue { task: number });
    }
    if (narrowed || kind_refused || suspension.is_some())
        && record(domain, number).expect("amended task live").phase == Phase::Active(Active::Due)
    {
        crate::domain::activate(domain, number, out);
    }
    out.push(Request::Acknowledged {
        reply_to: to,
        task: number,
        attempt,
        accepted: Accepted::New,
        parked: terminal_parks,
    });
}

pub(crate) fn was(phase: Phase) -> Was {
    match phase {
        Phase::Waiting => Was::Waiting,
        Phase::Active(active) => Was::Active(active),
        Phase::Closing(closing) => Was::Closing(closing),
        Phase::Held { was, .. } => was,
        Phase::Ended(_) => unreachable!("ended task cannot be held"),
    }
}

fn wall_after(env: &Env<Limits>, duration: skein_lib::Duration) -> skein_lib::Wall {
    skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(duration.as_nanos()))
}

fn failure(domain: &mut Domain, env: &Env<Limits>, number: u64, class: Class, reason: Option<Box<[u8]>>) -> Phase {
    let task = task_mut(domain, number).expect("failure names live task");
    let run = task.record.run_mut().expect("failure names a hosted task");
    crate::failures::add_try(&mut run.tries, class);
    run.refusals = 0;
    let times = run.tries.of(class);
    let retry = env.limits.retries.of(class);
    run.retry_notice =
        Some(crate::RetryNotice::Failed { class, count: times, allowance: retry.retries, reason: reason.clone() });
    fact(domain, Fact::Failed { task: number, class });
    if times > retry.retries {
        fact(domain, Fact::Held { task: number, why: Hold::Failures(class) });
        Phase::Held {
            was: Was::Active(Active::Due),
            why: Hold::Failures(class),
            source: match reason {
                Some(words) => Some(Box::new(crate::HoldSource::Preparation { words })),
                None => None,
            },
        }
    } else {
        let duration = crate::failures::backoff(times, retry, &mut domain.rng);
        Phase::Active(Active::BackingOff { until: wall_after(env, duration) })
    }
}

fn pause(domain: &mut Domain, env: &Env<Limits>, number: u64, reason: Option<Box<[u8]>>) -> Phase {
    let task = task_mut(domain, number).expect("pause names live task");
    let run = task.record.run_mut().expect("pause names a hosted task");
    run.refusals = run.refusals.saturating_add(1);
    let times = run.refusals;
    run.retry_notice = Some(crate::RetryNotice::Refused { count: times, reason });
    let duration = crate::failures::backoff(times, env.limits.retries.transient, &mut domain.rng);
    Phase::Active(Active::BackingOff { until: wall_after(env, duration) })
}

pub(crate) fn preparation_waiting(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    if domain.ready()
        && let Some(task) = record(domain, number)
        && task.phase == Phase::Active(Active::Preparing)
        && !ends::kept(domain, number).blocks_claims()
    {
        task_mut(domain, number).expect("preparing task").record.phase = Phase::Active(Active::Due);
        publish(domain, env, number, out);
        crate::domain::activate(domain, number, out);
    }
}

fn preparation_reason(reason: &[u8]) -> Box<[u8]> {
    Box::from(skein_lib::bytes::utf8_prefix(reason, skein_lib::length::usize_of(crate::REASON_BYTES)))
}

pub(crate) fn preparation_paused(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    reason: &[u8],
    out: &mut Queue<Request>,
) {
    if domain.ready()
        && let Some(task) = record(domain, number)
        && task.phase == Phase::Active(Active::Preparing)
        && task.run().is_some()
    {
        let phase = pause(domain, env, number, Some(preparation_reason(reason)));
        task_mut(domain, number).expect("prepared task exists").record.phase = phase;
        publish(domain, env, number, out);
    }
}

pub(crate) fn preparation_counted(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    class: Class,
    reason: &[u8],
    out: &mut Queue<Request>,
) {
    if domain.ready()
        && let Some(task) = record(domain, number)
        && task.phase == Phase::Active(Active::Preparing)
        && task.run().is_some()
    {
        let phase = failure(domain, env, number, class, Some(preparation_reason(reason)));
        task_mut(domain, number).expect("prepared task exists").record.phase = phase;
        publish(domain, env, number, out);
    }
}

pub(crate) fn hold(domain: &mut Domain, env: &Env<Limits>, number: u64, why: Hold, out: &mut Queue<Request>) {
    hold_from(domain, env, number, why, None, out);
}

pub(crate) fn hold_from(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    why: Hold,
    source: Option<Box<crate::HoldSource>>,
    out: &mut Queue<Request>,
) {
    if crate::placed::is_placed(why) {
        return;
    }
    if let Some(plan) = check_stop(domain, &crate::compound::Staged::new(0), env, number, why, source) {
        apply_stop(domain, env, plan, out);
    }
}

pub(crate) struct StopPlan {
    pub(crate) number: u64,
    pub(crate) why: Hold,
    pub(crate) attempt: Option<u64>,
    pub(crate) next: Phase,
}

pub(crate) fn check_stop(
    domain: &Domain,
    staged: &crate::compound::Staged,
    env: &Env<Limits>,
    number: u64,
    why: Hold,
    source: Option<Box<crate::HoldSource>>,
) -> Option<StopPlan> {
    if !crate::hold_origin::valid(&env.limits, why, source.as_deref()) {
        return None;
    }
    if !crate::boundary::valid_hold(why) {
        return None;
    }
    if !domain.ready() {
        return None;
    }
    let task = staged.record(domain, number)?;
    match task.phase {
        Phase::Held { why: current, source: ref previous, .. }
            if current == why && (source.is_none() || previous == &source) =>
        {
            return None;
        }
        Phase::Ended(_) => return None,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } => {}
    }
    let next = match task.phase.clone() {
        Phase::Held { was, source: previous, why: before } => {
            Phase::Held { was, why, source: if before == why && source.is_none() { previous } else { source } }
        }
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {
            Phase::Held { was: was(task.phase.clone()), why, source }
        }
    };
    Some(StopPlan { number, why, attempt: run_attempt(&task.phase), next })
}

pub(crate) fn apply_stop(domain: &mut Domain, env: &Env<Limits>, plan: StopPlan, out: &mut Queue<Request>) {
    let StopPlan { number, why, attempt, next } = plan;
    if let Some(attempt) = attempt {
        out.push(Request::Stop { task: number, attempt });
    }
    task_mut(domain, number).expect("hold names live task").record.phase = next;
    publish(domain, env, number, out);
    fact(domain, Fact::Held { task: number, why });
}

fn exceeded(domain: &mut Domain, number: u64, exceeded: crate::Exceeded) -> Phase {
    let task = task_mut(domain, number).expect("exceeded names live task");
    let run = task.record.run_mut().expect("exceedance names a hosted task");
    run.refusals = 0;
    run.retry_notice = None;
    let why = Hold::Exceeded(exceeded);
    fact(domain, Fact::Held { task: number, why });
    Phase::Held { was: Was::Active(Active::Due), why, source: None }
}

/// Fixed durable notice text (domain/tasks/lifecycle.md, 2).
pub(crate) const NOTHING_AWAITED_WORDS: &[u8] =
    b"Nothing more will come: your delegates have ended and no question waits. Finish with your result.";

/// A closer awaits work itself, not its deferral's condition or a holding that ends with the task
/// (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NothingAwaitedFor {
    Closer,
    Notice,
}

pub(crate) fn nothing_awaited(domain: &Domain, row: &crate::TaskRecord, rule: NothingAwaitedFor) -> bool {
    if row.phase != Phase::Active(Active::Idle)
        || row.flags.result_conversation()
        || !ends::for_record(row).finishes_alone()
        || !row.questions.is_empty()
        || (rule == NothingAwaitedFor::Notice && !row.connector_holdings().is_empty())
        || !row.delegates.is_empty()
    {
        return false;
    }
    for word in &row.inbox {
        if word.forced_result() {
            return false;
        }
    }
    if crate::questions::holdings::has_question(domain, row) || crate::decision_holdings::holds(domain, row.number) {
        return false;
    }
    if let Some(proposal) = &row.proposal {
        match proposal.state {
            crate::ProposalState::Pending { .. } => return false,
            crate::ProposalState::Accepted { .. }
            | crate::ProposalState::Rejected { .. }
            | crate::ProposalState::Withdrawn => {}
        }
    }
    let mut deferrals = None;
    for subscription in &row.subscriptions {
        match subscription.kind {
            // Only the end its closer brings can meet this watch.
            crate::SubscriptionKind::Task { target, held: false, .. }
                if rule == NothingAwaitedFor::Closer && target == row.number =>
            {
                continue;
            }
            crate::SubscriptionKind::Topic { .. } => continue,
            crate::SubscriptionKind::Task { target, .. } if record(domain, target).is_none() => continue,
            crate::SubscriptionKind::Task { .. } | crate::SubscriptionKind::Timer { .. } => {}
        }
        if rule == NothingAwaitedFor::Notice {
            return false;
        }
        if deferrals.is_none() {
            deferrals = Some(crate::questions::holdings::conditions::unmet_subscriptions(domain, row));
        }
        if !deferrals.as_ref().expect("deferrals collected").contains(&subscription.number) {
            return false;
        }
    }
    true
}

pub(crate) fn nothing_awaited_notice(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    message: u64,
    out: &mut Queue<Request>,
) {
    let Some(row) = record(domain, number) else { return };
    let Some(run) = row.run() else { return };
    let tries = run.tries.of(Class::Run);
    if !nothing_awaited(domain, row, NothingAwaitedFor::Notice)
        || crate::closer::named(row)
        || message == 0
        || message <= row.last_message
    {
        return;
    }
    let word = crate::Word {
        forced: false,
        number: message,
        from: crate::Party::Task(number),
        kind: crate::MessageKind::NothingAwaited,
        words: Box::from(NOTHING_AWAITED_WORDS),
        at: env.wall,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    };
    let prepared = crate::inbox::prepare(domain, &env.limits, number, word, crate::inbox::Admission::Merged)
        .expect("nothing-awaited notice shares the met slot");
    let task = task_mut(domain, number).expect("idle notice task live");
    task.record.last_message = message;
    task.record.inbox = prepared.inbox;
    crate::activity::message(&mut task.record, &prepared.activity_word, env.limits.inbox_messages, out);
    crate::context::messaged(domain, number, &prepared.word, out);
    let allowance = env.limits.retries.run.retries;
    // The notice is recorded even on the park past the allowance, but does not wake a held task.
    if tries >= allowance {
        let reason = crate::failed::nothing_awaited(allowance);
        let phase = failure(domain, env, number, Class::Run, Some(reason));
        task_mut(domain, number).expect("idle notice task live").record.phase = phase;
        publish(domain, env, number, out);
    } else {
        let task = task_mut(domain, number).expect("idle notice task remains live");
        let run = task.record.run_mut().expect("idle notice names a hosted task");
        crate::failures::add_try(&mut run.tries, Class::Run);
        publish(domain, env, number, out);
        crate::wake::after_message(domain, env, number, prepared.previous, prepared.word, out);
    }
}
