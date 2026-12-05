//! Admission of new priced turns and activation terminals over authentic task
//! counters.
//! Preflights lifecycle and eventual financial representability before mutation.
//! Keeps no receipt table; root owns exact transport payload replay proofs.
use crate::domain::{Domain, entrance, publish, record, refused, task_mut};
use crate::{Accepted, End, Limits, Refusal, Request, ResultFollowups, TaskResult};
use alloc::boxed::Box;
use skein_lib::{Env, Queue, ReplyTo};

fn check_charge(domain: &Domain, number: u64, cumulative: u64) -> Result<u64, Refusal> {
    let old = record(domain, number).expect("admission recipient live");
    let delta = cumulative.checked_sub(old.run_spent()).ok_or(Refusal::Turn)?;
    if delta > old.run_reserved() {
        return Err(Refusal::Funding);
    }
    let spent = old.numbers.spent.checked_add(delta).ok_or(Refusal::Funding)?;
    let _total = spent.checked_add(old.numbers.spent_below).ok_or(Refusal::Funding)?;
    if !crate::funders::representable(domain, number, delta) {
        return Err(Refusal::Funding);
    }
    Ok(spent)
}

fn post(
    domain: &mut Domain,
    environment: &Env<Limits>,
    number: u64,
    cumulative: u64,
    spent: u64,
    out: &mut Queue<Request>,
) {
    let task = task_mut(domain, number).expect("admitted recipient live");
    let delta = cumulative.checked_sub(task.record.run_spent()).expect("monotonic checked");
    if let Some(agent) = task.record.agent_mut() {
        agent.run_spent = cumulative;
        agent.run_reserved = agent.run_reserved.checked_sub(delta).expect("run allowance checked");
    }
    task.record.numbers.spent = spent;
    task.record.numbers.reserved = task.record.numbers.reserved.checked_sub(delta).expect("run reservation checked");
    publish(domain, environment, number, out);
}

pub(crate) struct Turned {
    pub(crate) number: u64,
    pub(crate) attempt: u64,
    pub(crate) turn: u32,
    pub(crate) read: Option<u64>,
    pub(crate) refusals: Box<[u64]>,
    pub(crate) offered: Option<u64>,
    pub(crate) outstanding: Box<[u64]>,
    pub(crate) holding_offers: Box<[u64]>,
    pub(crate) cumulative: u64,
}

pub(crate) fn turn(
    domain: &mut Domain,
    environment: &Env<Limits>,
    to: ReplyTo,
    turned: Turned,
    out: &mut Queue<Request>,
) {
    let Turned { number, attempt, turn, read, ref refusals, offered, ref outstanding, ref holding_offers, cumulative } =
        turned;
    if !domain.ready() {
        return refused(to, Some(number), Refusal::NotReady, out);
    }
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    let old = record(domain, number).expect("entrance checked");
    if old.agent().is_none() {
        return refused(to, Some(number), Refusal::Executor, out);
    }
    if attempt == 0 || old.attempt != attempt {
        return refused(to, Some(number), Refusal::Attempt, out);
    }
    if crate::run::run_attempt(&old.phase) != Some(attempt) || old.turn().checked_add(1) != Some(turn) {
        return refused(to, Some(number), Refusal::Turn, out);
    }
    let beyond_offer = match read {
        Some(number) => match offered {
            Some(high) => number > high,
            None => true,
        },
        None => false,
    };
    if beyond_offer
        || outstanding.len() > skein_lib::length::usize_of(environment.limits.run_inbox)
        || holding_offers.len() > skein_lib::length::usize_of(environment.limits.inbox_messages)
        || !crate::inbox::readable(domain, number, read, outstanding)
        || !crate::inbox::valid_refusals(domain, number, offered, refusals)
    {
        return refused(to, Some(number), Refusal::Read, out);
    }
    let spent = match check_charge(domain, number, cumulative) {
        Ok(spent) => spent,
        Err(why) => return refused(to, Some(number), why, out),
    };
    if old.last_reply() == u64::MAX {
        return refused(to, Some(number), Refusal::Turn, out);
    }
    finish_turn(domain, environment, to, turned, spent, out);
}

fn finish_turn(
    domain: &mut Domain,
    environment: &Env<Limits>,
    to: ReplyTo,
    turned: Turned,
    spent: u64,
    out: &mut Queue<Request>,
) {
    let Turned { number, attempt, turn, read, refusals, outstanding, holding_offers, cumulative, offered: _ } = turned;
    let keeps_words = crate::words::keeping(domain, record(domain, number).expect("turn admitted"));
    crate::inbox::keep_refusals(domain, number, &refusals);
    if let Some(read) = read {
        crate::questions::holdings::take(domain, number, read, Some(&outstanding), attempt, environment.wall);
        crate::decision_holdings::take(domain, number, read, Some(&outstanding), attempt, environment.wall);
    }
    let task = &mut task_mut(domain, number).expect("turn admitted").record;
    crate::connector_holdings::take(task, read, &outstanding, &holding_offers, attempt, environment.wall, out);
    task.last_activity = environment.wall;
    let receipt = crate::Heard { attempt: u32::try_from(attempt).unwrap_or(0), at: environment.wall };
    crate::words::take_entries(task, read, &outstanding, receipt.at);
    crate::inbox::take(task, read, Some(&outstanding), if keeps_words { Some(receipt) } else { None });
    let agent = task.agent_mut().expect("turn admits an agent");
    if let Some(session) = &mut agent.session {
        session.last = environment.wall;
    }
    agent.turn = turn;
    agent.ever_turned = true;
    agent.last_reply = agent.last_reply.checked_add(1).expect("reply ordinal admitted");
    let last_reply = agent.last_reply;
    crate::activity::append(task, environment.wall, crate::Line::Turn { reply: last_reply, attempt, turn, read }, out);
    let hint = crate::ReplyHint { number: last_reply, activity: task.activity, attempt, turn, at: environment.wall };
    let mut replies = skein_lib::List::with_capacity(environment.limits.inbox_messages);
    let mut inserted = false;
    for &reply in task.replies() {
        if !inserted && (hint.at, hint.number) > (reply.at, reply.number) {
            replies.push(hint).expect("bounded new reply hint");
            inserted = true;
        }
        if replies.len() == environment.limits.inbox_messages {
            break;
        }
        replies.push(reply).expect("bounded older reply hints");
    }
    if !inserted && replies.len() < environment.limits.inbox_messages {
        replies.push(hint).expect("bounded new reply hint");
    }
    task.agent_mut().expect("turn admits an agent").replies = replies.into_boxed();
    post(domain, environment, number, cumulative, spent, out);
    out.push(Request::TurnAcknowledged { reply_to: to, task: number, attempt, turn, accepted: Accepted::New });
}

pub(crate) fn answer_refusals(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    attempt: u64,
    refused: &[u64],
    offered: Option<u64>,
    out: &mut Queue<Request>,
) {
    let Some(old) = record(domain, number) else { return };
    if !domain.ready()
        || old.agent().is_none()
        || refused.is_empty()
        || refused.len() > skein_lib::length::usize_of(env.limits.inbox_messages)
        || attempt == 0
        || crate::run::run_attempt(&old.phase) != Some(attempt)
        || !crate::inbox::valid_refusals(domain, number, offered, refused)
    {
        return;
    }
    crate::inbox::keep_refusals(domain, number, refused);
    publish(domain, env, number, out);
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one charged result preflights and settles its follow-ups atomically"
)]
pub(crate) fn activation(
    domain: &mut Domain,
    environment: &Env<Limits>,
    to: ReplyTo,
    ended: crate::run::Ended,
    cumulative: u64,
    reads_project: bool,
    bindings: &[Option<crate::CharterBinding>],
    out: &mut Queue<Request>,
) {
    let crate::run::Ended { number, attempt, end, stopped, saved, park, quiet_news_due } = ended;
    if !domain.ready() {
        return refused(to, Some(number), Refusal::NotReady, out);
    }
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    let old = record(domain, number).expect("entrance checked");
    let Some(run) = old.run() else {
        return refused(to, Some(number), Refusal::Attempt, out);
    };
    if attempt == 0 || crate::run::run_attempt(&old.phase) != Some(attempt) || run.last_answer == Some(attempt) {
        return refused(to, Some(number), Refusal::Attempt, out);
    }
    if crate::run::refuses_job_end(old.executor(), &end) {
        return refused(to, Some(number), Refusal::Executor, out);
    }
    if !crate::run::saved_within(saved.as_deref(), &environment.limits) {
        return refused(to, Some(number), Refusal::Contract, out);
    }
    let spent = match check_charge(domain, number, cumulative) {
        Ok(spent) => spent,
        Err(why) => return refused(to, Some(number), why, out),
    };
    let charge = cumulative.checked_sub(old.run_spent()).expect("charge preflighted");
    // Admission must skip result follow-ups when the shared ending rule parks it.
    let valid = match &end {
        End::Finished { result, .. } => {
            crate::run::invalid_result(&old.contract, result, &environment.limits).is_none()
        }
        End::FinishedWithFollowups { result, followups } => {
            crate::run::invalid_followups(&old.contract, result, followups, &environment.limits).is_none()
        }
        End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => true,
    };
    let kept = crate::run::ends::kept(domain, number);
    let parked = kept.discards(&end) || valid && (kept.run_parks(&end) || kept.parks_for_closer(&end));
    let admitted_end = if parked { End::Parked } else { end.clone() };
    match &admitted_end {
        End::Finished { result, cancel_delegates } => {
            if crate::run::result_bytes(result) > skein_lib::length::usize_of(environment.limits.result_bytes) {
                return refused(to, Some(number), Refusal::Contract, out);
            }
            let closing = match old.phase {
                crate::Phase::Closing(_) | crate::Phase::Held { was: crate::Was::Closing(_), .. } => true,
                crate::Phase::Waiting
                | crate::Phase::Active(_)
                | crate::Phase::Held { was: crate::Was::Waiting | crate::Was::Active(_), .. }
                | crate::Phase::Ended(_) => false,
            };
            if !closing
                && crate::run::valid_result(&old.contract, result, &environment.limits)
                && !cancel_delegates
                && !old.delegates.is_empty()
            {
                return out.push(Request::Refused {
                    reply_to: to,
                    problem: crate::Problem::live_delegates(number, &old.delegates),
                });
            }
        }
        End::FinishedWithFollowups { result, followups } => {
            if crate::run::result_bytes(result) > skein_lib::length::usize_of(environment.limits.result_bytes) {
                return refused(to, Some(number), Refusal::Contract, out);
            }
            if !run.narrowing
                && crate::run::invalid_followups(&old.contract, result, followups, &environment.limits).is_none()
            {
                let TaskResult::Verdict { .. } = result else {
                    return refused(to, Some(number), Refusal::Contract, out);
                };
                if !old.delegates.is_empty() {
                    return out.push(Request::Refused {
                        reply_to: to,
                        problem: crate::Problem::live_delegates(number, &old.delegates),
                    });
                }
                match followups {
                    ResultFollowups::Delegates(batch) => {
                        if let Err(problem) = crate::batch::check_direct_followups(
                            domain,
                            &environment.limits,
                            number,
                            charge,
                            batch,
                            reads_project,
                            bindings,
                        ) {
                            return crate::capacity::refused(domain, environment, to, problem, out);
                        }
                    }
                    ResultFollowups::Proposal(proposal) => {
                        if !crate::proposals::check_result(domain, environment, number, proposal) {
                            return refused(to, Some(number), Refusal::Contract, out);
                        }
                    }
                }
            }
        }
        End::Exceeded(_)
        | End::Parked
        | End::Failed(_)
        | End::FailedWithReason { .. }
        | End::Refused
        | End::RefusedWithReason { .. }
        | End::Suspended(_)
        | End::Recheck => {}
    }
    let result_admitted = match &admitted_end {
        End::FinishedWithFollowups { result, followups } => {
            !run.narrowing
                && crate::run::invalid_followups(&old.contract, result, followups, &environment.limits).is_none()
        }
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
    post(domain, environment, number, cumulative, spent, out);
    crate::run::activation(
        domain,
        environment,
        to,
        crate::run::Ended { number, attempt, end: end.clone(), stopped, saved, park, quiet_news_due },
        out,
    );
    match (&end, result_admitted) {
        (End::FinishedWithFollowups { followups: ResultFollowups::Delegates(batch), .. }, true) => {
            crate::domain::remember_result_followups(domain, &environment.limits, number, batch);
            crate::domain::make_admitted(
                domain,
                environment,
                crate::Party::Task(number),
                crate::MakeOrigin::Ordinary(None),
                batch.clone(),
                bindings,
                out,
            );
        }
        (End::FinishedWithFollowups { followups: ResultFollowups::Proposal(proposal), .. }, true) => {
            crate::proposals::propose_result(domain, environment, (**proposal).clone(), out);
        }
        (End::FinishedWithFollowups { .. }, false)
        | (
            End::Finished { .. }
            | End::Exceeded(_)
            | End::Parked
            | End::Failed(_)
            | End::FailedWithReason { .. }
            | End::Refused
            | End::RefusedWithReason { .. }
            | End::Suspended(_)
            | End::Recheck,
            _,
        ) => {}
    }
}
