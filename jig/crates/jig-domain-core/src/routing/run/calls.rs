//! Named run calls, turns and terminals routed to tasks, authority and the root
//! (`domain/engine/vocabulary.md`, section 1.4 and `domain/engine/executors.md`). Delegation and preparation
//! are separate families so each route file stays under 1,500 lines.

use super::{Call, Proposing};
use crate::engine::host::Assemble;
use crate::engine::hosts::HostWork;
use crate::engine::{Peer, Request};
use crate::{
    CallHolder, CallKey, CallPart, CallRecord, Carrying, Core, CoreRecord, Limits, Output, Record, RoutedCall,
    ToolKind, Write,
    routing::{Work, run::delegation::propose_batch},
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{
    ops::{Act, Actor, Amending, Batch, NotePlace, Op, Proposed, party},
    requests::ApplicationScope,
};
use jig_domain_tasks as tasks;
use party::{EscalationDecision, ProposalDecision, Proposer};
use skein_lib::{Env, Queue, ReplyTo, Token};

fn connector_topic(kind: tasks::SubscriptionKind) -> Option<(u16, u64)> {
    match kind {
        tasks::SubscriptionKind::Topic { connector, topic } => Some((connector, topic)),
        tasks::SubscriptionKind::Task { .. } | tasks::SubscriptionKind::Timer { .. } => None,
    }
}

pub(crate) fn call_decision(core: &mut Core, out: &mut Queue<Output>, to: ReplyTo, key: CallKey, part: CallPart) {
    call_decision_with_executors(core, out, to, key, part, Box::new([]));
}

pub(super) fn call_decision_with_executors(
    core: &mut Core,
    out: &mut Queue<Output>,
    to: ReplyTo,
    key: CallKey,
    part: CallPart,
    executors: Box<[authority::ExecutorFinding]>,
) {
    if !core.decide_pending_call(key, part.clone()) {
        return;
    }
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Call(CallRecord {
        key,
        part: part.clone(),
        settled: core.calls.settled(key).cloned(),
    }))))));
    out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer { to, key, part, executors }))));
}

pub(crate) fn admit_named_call(core: &mut Core, out: &mut Queue<Output>, to: ReplyTo, key: CallKey) -> Option<ReplyTo> {
    if !core.current_proof(key.task, key.attempt) {
        return None;
    }
    if let Some(part) = core.calls.decision(key) {
        out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
            to,
            key,
            part: part.clone(),
            executors: Box::new([]),
        }))));
        return None;
    }
    if !core.calls.reserve_call(key, CallHolder::Routed) {
        out.push(Output::Host(HostWork::CallBusy { to }));
        return None;
    }
    Some(to)
}

pub(crate) fn escalation_refused(
    core: &mut Core,
    to: ReplyTo,
    key: CallKey,
    task: u64,
    why: tasks::Refusal,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    call_decision(
        core,
        &mut out,
        to,
        key,
        CallPart::EscalationRefused(tasks::Problem {
            task: Some(task),
            why,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }),
    );
    out
}

pub(crate) fn proposal_refused(core: &mut Core, to: ReplyTo, key: CallKey, why: tasks::Refusal) -> Queue<Output> {
    let mut out = Queue::uncapped();
    call_decision(
        core,
        &mut out,
        to,
        key,
        CallPart::ProposalRefused(tasks::Problem {
            task: Some(key.task),
            why,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }),
    );
    out
}

#[expect(clippy::too_many_lines, reason = "one exhaustive authenticated task proposal dispatcher")]
pub(crate) fn named_proposal_accept(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    proposal: tasks::Proposal,
) -> Queue<Output> {
    let token = to.into_token();
    let to = ReplyTo::new(token);
    if crate::routing::party::proposal_revisions::call(core, work, token, key, &proposal) {
        return Queue::uncapped();
    }
    if let Err(problem) =
        core.check_proposal_recipes(&env.limits, tasks::Party::Task(proposal.proposer), &proposal.action)
    {
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, to, key, CallPart::ProposalRefused(problem));
        return out;
    }
    let result_followups = core.tasks.result_proposal(proposal.proposer, proposal.number);
    if let Err(why) = core.proposal_accept_allowed(
        &env.limits,
        proposal.proposer,
        key.task,
        proposal.project,
        &proposal.action,
        env.wall,
    ) {
        return proposal_refused(core, to, key, why);
    }
    if crate::admission::proposals::placed_release(&proposal.action) {
        let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return proposal_refused(core, to, key, tasks::Refusal::Busy);
        };
        let token = core.flights.fly_call(token, RoutedCall::Decide { key, proposal: proposal.number });
        work.push(Work::Tasks(tasks::Event::DecideProposal {
            reply_to: ReplyTo::new(token),
            proposer: proposal.proposer,
            proposal: proposal.number,
            message: Some(message),
            by: tasks::Party::Task(key.task),
            decision: tasks::ProposalDecision::Accept,
        }));
        return Queue::uncapped();
    }
    match proposal.action {
        tasks::ProposalAction::Effect { connector, .. } | tasks::ProposalAction::ProcedureEffect { connector, .. } => {
            let owner = core.flights.effect_owner();
            return crate::effects::start(
                core,
                env,
                owner,
                connector,
                crate::EffectOrigin::Accept {
                    to,
                    key: Some(key),
                    proposal: Box::new(proposal),
                    by: tasks::Party::Task(key.task),
                },
            );
        }
        tasks::ProposalAction::Settings { .. }
        | tasks::ProposalAction::Batch(_)
        | tasks::ProposalAction::Amend { .. }
        | tasks::ProposalAction::Widen { .. }
        | tasks::ProposalAction::ReleasePlaced { .. }
        | tasks::ProposalAction::Release { .. } => {}
    }
    let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        return proposal_refused(core, to, key, tasks::Refusal::Busy);
    };
    let token = to.into_token();
    let event = match proposal.action {
        tasks::ProposalAction::Settings { .. } => unreachable!("tasks cannot accept settings"),
        tasks::ProposalAction::Effect { .. } | tasks::ProposalAction::ProcedureEffect { .. } => {
            unreachable!("effect accepted through its connector")
        }
        tasks::ProposalAction::Batch(mut batch) => {
            crate::admission::deadlines::resolve(&mut batch, env.wall);
            let creator =
                if proposal.as_holder { tasks::Party::Task(key.task) } else { tasks::Party::Task(proposal.proposer) };
            for member in &mut batch {
                member.funder = tasks::Funder::Task(key.task);
            }
            if result_followups {
                tasks::Event::MakeResultFollowups {
                    reads_project: false,
                    reply_to: ReplyTo::new(token),
                    proposer: proposal.proposer,
                    proposal: proposal.number,
                    batch,
                }
            } else {
                tasks::Event::Make {
                    reads_project: false,
                    maker: None,
                    places: Box::new([]),
                    reply_to: ReplyTo::new(token),
                    creator,
                    batch,
                }
            }
        }
        tasks::ProposalAction::Amend { task, amendment, .. } => {
            let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                return proposal_refused(core, ReplyTo::new(token), key, tasks::Refusal::Busy);
            };
            let Some(current) = core.tasks.delegation(task) else {
                return proposal_refused(core, ReplyTo::new(token), key, tasks::Refusal::Unknown);
            };
            let after = crate::translate::tasks_authority(amendment.authority.as_ref().unwrap_or(&current.authority));
            let before = crate::translate::tasks_authority(&current.authority);
            let stop_run = !authority::at_most(&before, &after, &core.authority.rules().implies);
            tasks::Event::Amend {
                reads_project: false,
                operation: tasks::Amend {
                    funder: Some(tasks::Funder::Task(key.task)),
                    task,
                    message,
                    stop_run,
                    amendment: Box::new(amendment),
                },
                places: Box::new([]),
                reply_to: ReplyTo::new(token),
                by: tasks::Party::Task(key.task),
            }
        }
        tasks::ProposalAction::Widen { task, authority } => {
            let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                return proposal_refused(core, ReplyTo::new(token), key, tasks::Refusal::Busy);
            };
            tasks::Event::Amend {
                reads_project: false,
                operation: tasks::Amend {
                    funder: Some(tasks::Funder::Task(key.task)),
                    task,
                    message,
                    stop_run: false,
                    amendment: Box::new(tasks::Amendment {
                        wake_mark: None,
                        cadence: None,
                        name: None,
                        tracked: None,
                        addressed: None,
                        release: None,
                        instructions: None,
                        spec: None,
                        wake: None,
                        dependencies: None,
                        authority: Some(authority),
                        llm: None,
                        reason: proposal.reason,
                    }),
                },
                places: Box::new([]),
                reply_to: ReplyTo::new(token),
                by: tasks::Party::Task(key.task),
            }
        }
        tasks::ProposalAction::ReleasePlaced { task, .. } | tasks::ProposalAction::Release { task } => {
            tasks::Event::Release {
                reply_to: ReplyTo::new(token),
                by: tasks::Party::Task(key.task),
                operation: tasks::Release { task, revision: None, again: None, message: None },
            }
        }
    };
    let token = core.flights.fly_call(
        token,
        RoutedCall::Accepting { key, proposer: proposal.proposer, proposal: proposal.number, message },
    );
    work.push(Work::Tasks(crate::routing::flight::bind(event, token)));
    Queue::uncapped()
}

pub(crate) fn named_proposal_decide(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    call: Call,
    proposer: u64,
    proposal: u64,
    choice: ProposalDecision,
) -> Queue<Output> {
    let Call { to, key } = call;
    let Some(pending) = core.tasks.proposal(proposer, proposal) else {
        return proposal_refused(core, to, key, tasks::Refusal::Unknown);
    };
    let current = match pending.state {
        tasks::ProposalState::Pending { holder, .. } => holder,
        tasks::ProposalState::Accepted { .. }
        | tasks::ProposalState::Rejected { .. }
        | tasks::ProposalState::Withdrawn => {
            return proposal_refused(core, to, key, tasks::Refusal::State);
        }
    };
    if current != tasks::ProposalHolder::Task(key.task) {
        return proposal_refused(core, to, key, tasks::Refusal::Reference);
    }
    let next = match choice {
        ProposalDecision::Accept => return named_proposal_accept(core, env, work, to, key, pending),
        ProposalDecision::Reject { reason } => tasks::ProposalDecision::Reject { reason },
        ProposalDecision::Pass => {
            let Some(holder) = core.proposal_holder(
                &env.limits,
                proposer,
                &pending.action,
                pending.as_holder,
                Some(current),
                env.wall,
            ) else {
                return proposal_refused(core, to, key, tasks::Refusal::Reference);
            };
            tasks::ProposalDecision::Pass { holder }
        }
    };
    let message = match next {
        tasks::ProposalDecision::Reject { .. } => match crate::fresh(&mut core.counters, crate::Family::Message) {
            Some(message) => Some(message),
            None => return proposal_refused(core, to, key, tasks::Refusal::Busy),
        },
        tasks::ProposalDecision::Pass { .. } => None,
        tasks::ProposalDecision::Accept => unreachable!("accept routed through action"),
    };
    let token = to.into_token();
    let token = core.flights.fly_call(token, RoutedCall::Decide { key, proposal });
    work.push(Work::Tasks(tasks::Event::DecideProposal {
        reply_to: ReplyTo::new(token),
        proposer,
        proposal,
        message,
        by: tasks::Party::Task(key.task),
        decision: next,
    }));
    Queue::uncapped()
}

pub(crate) fn named_propose(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    proposing: Proposing,
    mut action: tasks::ProposalAction,
    staged_effect: &mut Option<(u16, Token)>,
) -> Queue<Output> {
    let Proposing { to, key, reason, as_holder } = proposing;
    if reason.len() > skein_lib::length::usize_of(env.limits.tasks.message_bytes) {
        return proposal_refused(core, to, key, tasks::Refusal::Read);
    }
    let Some(context) = core.tasks.delegation(key.task) else {
        return proposal_refused(core, to, key, tasks::Refusal::Unknown);
    };
    if let tasks::ProposalAction::Widen { task, .. } = &mut action {
        *task = key.task;
    }
    core.keep_proposal_models(key.task, &mut action);
    if let tasks::ProposalAction::ReleasePlaced { task, hold, revision } = &action
        && let Err(why) = core.release_proposal_admit(key.task, *task, *hold, *revision, env.limits.tasks.depth)
    {
        if let tasks::Refusal::HoldRevision { revision } = why {
            let mut out = Queue::uncapped();
            call_decision(
                core,
                &mut out,
                to,
                key,
                CallPart::Moved { task: *task, now: jig_domain_people::Moved::PlacedHold { revision } },
            );
            return out;
        }
        return proposal_refused(core, to, key, why);
    }
    if let tasks::ProposalAction::Amend { task, revision, amendment } = &action
        && let Err(jig_domain_people::Refusal::Moved { now }) = core.party_amend_revision(*task, *revision, amendment)
    {
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, to, key, CallPart::Moved { task: *task, now });
        return out;
    }
    if let Err(why) = core.proposal_admit_action(context.project, &action, env.wall) {
        return proposal_refused(core, to, key, why);
    }
    let Some(holder) = core.proposal_holder(&env.limits, key.task, &action, as_holder, None, env.wall) else {
        return proposal_refused(core, to, key, tasks::Refusal::Reference);
    };
    if !crate::acts::bounds::proposal_has_recipient(core, holder) {
        return proposal_refused(core, to, key, tasks::Refusal::Unproposable);
    }
    let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        return proposal_refused(core, to, key, tasks::Refusal::Busy);
    };
    let token = to.into_token();
    let token = core.flights.fly(crate::routing::flight::Flight::Call {
        request: token,
        route: RoutedCall::Propose { key, proposal: number },
        effect: staged_effect.take(),
    });
    work.push(Work::Tasks(tasks::Event::Propose {
        reply_to: ReplyTo::new(token),
        proposal: tasks::Proposal {
            number,
            proposer: key.task,
            project: context.project,
            action,
            reason,
            as_holder,
            state: tasks::ProposalState::Pending { holder, since: env.wall, holding: None },
        },
    }));
    Queue::uncapped()
}

pub(crate) fn named_escalation(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    call: Call,
    task: u64,
    revision: u64,
    choice: EscalationDecision,
) -> Queue<Output> {
    let Call { to, key } = call;
    let Some(context) = core.tasks.escalation(task) else {
        return escalation_refused(core, to, key, task, tasks::Refusal::Unknown);
    };
    let (current, holder) = match context.escalation {
        tasks::Escalation::Waiting { revision, holder, .. } => (revision, holder),
        tasks::Escalation::Unheld { .. } | tasks::Escalation::Routing { .. } | tasks::Escalation::Rejected { .. } => {
            return escalation_refused(core, to, key, task, tasks::Refusal::State);
        }
    };
    if let Err(jig_domain_people::Refusal::Moved { now }) = core.hold_revision(task, revision) {
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, to, key, CallPart::Moved { task, now });
        return out;
    }
    if current != revision || holder != tasks::EscalationHolder::Task(key.task) {
        return escalation_refused(core, to, key, task, tasks::Refusal::Reference);
    }
    let role = core.people.role(context.requester, context.project);
    let mut passed_up = false;
    let semantic = match choice {
        EscalationDecision::Release => {
            if core.escalation_recipient(&env.limits, &context, role) == Some(holder) {
                tasks::EscalationDecision::Release
            } else {
                let Some(next) = core.escalation_recipient_after(&env.limits, &context, role, Some(holder)) else {
                    return escalation_refused(core, to, key, task, tasks::Refusal::Funding);
                };
                passed_up = true;
                tasks::EscalationDecision::Pass { holder: next }
            }
        }
        EscalationDecision::Reject { reason } => tasks::EscalationDecision::Reject { reason },
        EscalationDecision::Pass => {
            let Some(next) = core.escalation_recipient_after(&env.limits, &context, role, Some(holder)) else {
                return escalation_refused(core, to, key, task, tasks::Refusal::Reference);
            };
            tasks::EscalationDecision::Pass { holder: next }
        }
    };
    let entry = match semantic {
        tasks::EscalationDecision::Pass { .. } => match crate::fresh(&mut core.counters, crate::Family::Message) {
            Some(entry) => Some(entry),
            None => return escalation_refused(core, to, key, task, tasks::Refusal::Busy),
        },
        tasks::EscalationDecision::Release | tasks::EscalationDecision::Reject { .. } => None,
    };
    let token = to.into_token();
    let token = core.flights.fly_call(token, RoutedCall::Escalation { key, task, revision, passed_up });
    work.push(Work::Tasks(tasks::Event::DecideEscalation {
        reply_to: ReplyTo::new(token),
        task,
        revision,
        by: tasks::EscalationDecider::Task(key.task),
        entry,
        decision: semantic,
    }));
    Queue::uncapped()
}

/// A run has one operation. Reject unoffered forms before touching call state.
pub(crate) fn act(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Act,
    carrying: Option<Carrying>,
    models: &[Box<[u8]>],
    application_answer: bool,
) -> Queue<Output> {
    let mut offered = true;
    for op in &act.ops {
        if !authority::offered(&act.by, op) {
            offered = false;
            break;
        }
    }
    let Act { by, scope, mut ops, compound } = act;
    let Actor::Run { call: key, reply: to } = by else { unreachable!("run act") };
    if !offered || compound || ops.len() != 1 {
        return unavailable(to, key);
    }
    let op = ops.swap_remove(0).expect("one run operation");
    let continuation = if let Op::Create { .. } = op { true } else { application_answer };
    if core.stopping() {
        if continuation {
            return crate::routing::stopping::continued_call(core, to, key);
        }
        return crate::routing::stopping::call(to);
    }
    let mut out = Queue::uncapped();
    let Some(to) = admit_continuation(core, &mut out, to, key, continuation) else { return out };
    if !models.is_empty() || !in_project(core, key.task, scope) {
        core.calls.release_pending_call(key);
        return unavailable(to, key);
    }
    decide_act(core, env, work, Call { to, key }, op, carrying, application_answer)
}

fn admit_continuation(
    core: &mut Core,
    out: &mut Queue<Output>,
    to: ReplyTo,
    key: CallKey,
    continuation: bool,
) -> Option<ReplyTo> {
    if continuation && core.calls.owner(key) == Some(CallHolder::Application) {
        // The application hands on its reserved place after judging the call.
        if !core.current_proof(key.task, key.attempt) {
            core.calls.release_pending_call(key);
            return None;
        }
        core.calls.handoff_call(key, CallHolder::Application, CallHolder::Routed);
        Some(to)
    } else {
        admit_named_call(core, out, to, key)
    }
}

pub(crate) fn card(
    core: &mut Core,
    env: &Env<Limits>,
    call: Call,
    project: u32,
    link: tasks::CardLink,
    words: Box<[u8]>,
) -> Queue<Output> {
    let Call { to, key } = call;
    if core.stopping() {
        return crate::routing::stopping::continued_call(core, to, key);
    }
    let mut out = Queue::uncapped();
    let Some(to) = admit_continuation(core, &mut out, to, key, true) else { return out };
    let Ok(attempt) = u32::try_from(key.attempt) else {
        core.calls.release_pending_call(key);
        return unavailable(to, key);
    };
    let listed = match core.tasks.task(key.task) {
        Some(row) => core.answers_own(row),
        None => false,
    };
    let deployment = core.counters.deployment();
    let act = tasks::MakingCard {
        conversation: key.task,
        attempt,
        project,
        listed,
        link,
        words,
        number: deployment.tasks.checked_add(1),
        bound: core.deferral_bound(link.asker, link.question),
        subscription: deployment.messages.checked_add(1),
    };
    let (mut out, result) = crate::routing::task::make_card(core, env, act);
    let tasks::CardLink { asker, question } = link;
    let part = match result {
        Ok(task) => CallPart::Carded { asker, question, task },
        Err(why) => CallPart::CardRefused { question, why },
    };
    call_decision(core, &mut out, to, key, part);
    out
}

fn unavailable(to: ReplyTo, key: CallKey) -> Queue<Output> {
    let mut out = Queue::uncapped();
    // Like an unavailable read or effect, this answer has no call row to render durably.
    out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect { to, key, part: CallPart::Unavailable }))));
    out
}

fn application_question(
    core: &Core,
    conversation: u64,
    asker: u64,
    question: u64,
) -> Result<Option<u64>, tasks::Refusal> {
    let row = core.tasks.task(conversation).ok_or(tasks::Refusal::Unknown)?;
    let ticket = core.tasks.question_ticket(asker, question).ok_or(tasks::Refusal::Reference)?;
    if ticket.asker != asker || !Core::conversation_may_answer(row, ticket) {
        return Err(tasks::Refusal::Reference);
    }
    if let Some(by) = ticket.by {
        return Err(tasks::Refusal::QuestionAnswered { question, by });
    }
    Ok(Some(question))
}

fn is_conversation(core: &Core, task: u64) -> bool {
    if let Some(row) = core.tasks.task(task) { row.flags.conversation } else { false }
}

fn in_project(core: &Core, task: u64, scope: ApplicationScope) -> bool {
    if let Some(row) = core.tasks.task(task) { scope == ApplicationScope::Project(row.project) } else { false }
}

#[expect(clippy::too_many_lines, reason = "the operation vocabulary routes its finite task continuations")]
fn decide_act(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    call: Call,
    op: Op,
    carrying: Option<Carrying>,
    application_answer: bool,
) -> Queue<Output> {
    let Call { to, key } = call;
    let mut out = Queue::uncapped();
    if let Op::EditNote { place, name, change } = op {
        let NotePlace::Notes(scope) = *place else { unreachable!("run note place") };
        let party::NoteChange::Delete { recalled } = *change else { unreachable!("run note edit") };
        if carrying.is_some() {
            core.calls.release_pending_call(key);
            return unavailable(to, key);
        }
        return crate::routing::party::delete(core, work, Call { to, key }, scope, name, recalled);
    }
    if let Some(part) = core.authorize_tool(key, op_tool_kind(core, key.task, &op)) {
        call_decision(core, &mut out, to, key, part);
        return out;
    }
    if let Op::Propose { proposed: Proposed::Settings { against, digest }, reason, .. } = &op {
        if let Some(Carrying::Proposed(set)) = carrying
            && set.against == *against
            && set.reason == *reason
            && set.digest() == *digest
        {
            return crate::routing::settings::dispatch::propose_run(core, env, work, to, key, *set);
        }
        core.calls.release_pending_call(key);
        return unavailable(to, key);
    }
    if carrying.is_some() {
        core.calls.release_pending_call(key);
        return unavailable(to, key);
    }
    let token = to.into_token();
    if malformed_recording(&op, env.limits.tasks.inbox_messages) {
        call_decision(
            core,
            &mut out,
            ReplyTo::new(token),
            key,
            CallPart::MessageRefused(tasks::Problem::new(Some(key.task), tasks::Refusal::Read)),
        );
        return out;
    }
    match op {
        Op::Create { batch } => {
            let Batch::Tasks(batch) = batch else { unreachable!("run batch") };
            return super::delegation::delegate(core, env, work, ReplyTo::new(token), key, batch);
        }
        Op::MarkRead { messages } => {
            let token = core.flights.fly_call(token, RoutedCall::MarkRead(key));
            work.push(Work::Tasks(tasks::Event::RecordWords {
                reply_to: ReplyTo::new(token),
                task: key.task,
                messages,
            }));
        }
        Op::Message { task: target, kind, words } => {
            let mut conversation_answer = None;
            if let tasks::MessageKind::Answer { question } = kind {
                let admission = if application_answer
                    && (core.config.person_answers() || is_conversation(core, key.task))
                {
                    application_question(core, key.task, target, question)
                } else if core.config.person_answers() && core.people.question_person(key.task, question).is_some() {
                    Err(tasks::Refusal::PersonAnswers { question })
                } else {
                    Ok(None)
                };
                match admission {
                    Ok(answer) => conversation_answer = answer,
                    Err(why) => {
                        call_decision(
                            core,
                            &mut out,
                            ReplyTo::new(token),
                            key,
                            CallPart::MessageRefused(tasks::Problem::new(Some(target), why)),
                        );
                        return out;
                    }
                }
            }
            let Some(context) = core.tasks.delegation(key.task) else {
                call_decision(
                    core,
                    &mut out,
                    ReplyTo::new(token),
                    key,
                    CallPart::MessageRefused(tasks::Problem {
                        task: Some(key.task),
                        why: tasks::Refusal::Unknown,
                        blocked_by: None,
                        recipe: None,
                        capacity: None,
                        deferral: None,
                    }),
                );
                return out;
            };
            let project = context.project;
            let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                call_decision(
                    core,
                    &mut out,
                    ReplyTo::new(token),
                    key,
                    CallPart::MessageRefused(tasks::Problem {
                        task: Some(target),
                        why: tasks::Refusal::Busy,
                        blocked_by: None,
                        recipe: None,
                        capacity: None,
                        deferral: None,
                    }),
                );
                return out;
            };
            let token = core.flights.fly_call(token, RoutedCall::Message(key));
            let reply_to = ReplyTo::new(token);
            let operation = tasks::Message {
                task: target,
                word: tasks::Word {
                    forced: false,
                    number,
                    from: tasks::Party::Task(key.task),
                    kind,
                    words,
                    at: env.wall,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            };
            let event = match conversation_answer {
                Some(question) => {
                    tasks::Event::ApplicationQuestionAnswer { reply_to, project, asked: key.task, question, operation }
                }
                None => tasks::Event::Message { reply_to, project, operation },
            };
            work.push(Work::Tasks(event));
        }
        Op::DeferHolding { subject, until, words } => {
            if let Ok(attempt) = u32::try_from(key.attempt)
                && let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message)
            {
                let token = core.flights.fly_call(token, RoutedCall::Message(key));
                work.push(Work::Tasks(tasks::Event::DeferSubject {
                    reply_to: ReplyTo::new(token),
                    task: key.task,
                    subject,
                    attempt,
                    until,
                    words,
                    message,
                }));
            } else {
                call_decision(
                    core,
                    &mut out,
                    ReplyTo::new(token),
                    key,
                    CallPart::MessageRefused(tasks::Problem::new(Some(key.task), tasks::Refusal::Busy)),
                );
            }
        }
        Op::Defer { task: asker, question, until, words } => {
            let Some(row) = core.tasks.task(key.task) else { unreachable!("authorized live task") };
            let project = row.project;
            let attempt = u32::try_from(key.attempt).ok();
            let subscription = match until {
                tasks::DeferUntil::Answer { .. } => None,
                tasks::DeferUntil::Task { .. } | tasks::DeferUntil::At { .. } => {
                    crate::fresh(&mut core.counters, crate::Family::Message)
                }
            };
            let needs_subscription = match until {
                tasks::DeferUntil::Answer { .. } => false,
                tasks::DeferUntil::Task { .. } | tasks::DeferUntil::At { .. } => true,
            };
            if let Some(attempt) = attempt
                && (!needs_subscription || subscription.is_some())
            {
                let token = core.flights.fly_call(token, RoutedCall::Message(key));
                work.push(Work::Tasks(tasks::Event::Defer {
                    reply_to: ReplyTo::new(token),
                    project,
                    task: key.task,
                    attempt,
                    asker,
                    question,
                    until,
                    words,
                    at: env.wall,
                    bound: core.deferral_bound(asker, question),
                    subscription,
                    reads_project: false,
                }));
            } else {
                call_decision(
                    core,
                    &mut out,
                    ReplyTo::new(token),
                    key,
                    CallPart::MessageRefused(tasks::Problem::new(Some(key.task), tasks::Refusal::Busy)),
                );
            }
        }
        Op::Introduce { left, right } => {
            let token = core.flights.fly_call(token, RoutedCall::Introduce(key));
            work.push(Work::Tasks(tasks::Event::Introduce {
                reply_to: ReplyTo::new(token),
                by: key.task,
                left,
                right,
            }));
        }
        Op::Subscribe { kind } => {
            let Some(subscription) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                call_decision(
                    core,
                    &mut out,
                    ReplyTo::new(token),
                    key,
                    CallPart::SubscriptionRefused(tasks::Problem {
                        task: Some(key.task),
                        why: tasks::Refusal::Busy,
                        blocked_by: None,
                        recipe: None,
                        capacity: None,
                        deferral: None,
                    }),
                );
                return out;
            };
            let topic = connector_topic(kind);
            let token = core.flights.fly_call(token, RoutedCall::Subscribe { key, subscription, topic });
            work.push(Work::Tasks(tasks::Event::Subscribe {
                reads_project: false,
                reply_to: ReplyTo::new(token),
                task: key.task,
                subscription: tasks::Subscription { number: subscription, kind },
            }));
        }
        Op::Unsubscribe { subscription } => {
            let mut route = RoutedCall::Unsubscribe { key, subscription, topic: None, timer: false };
            if let Some(task) = core.tasks.task(key.task) {
                for interest in &task.subscriptions {
                    if interest.number == subscription {
                        route = RoutedCall::Unsubscribe {
                            key,
                            subscription: interest.number,
                            topic: connector_topic(interest.kind),
                            timer: match interest.kind {
                                tasks::SubscriptionKind::Timer { .. } => true,
                                tasks::SubscriptionKind::Task { .. } | tasks::SubscriptionKind::Topic { .. } => false,
                            },
                        };
                        break;
                    }
                }
            }
            let token = core.flights.fly_call(token, route);
            work.push(Work::Tasks(tasks::Event::Unsubscribe {
                reply_to: ReplyTo::new(token),
                task: key.task,
                subscription,
            }));
        }
        Op::Release { task: target, revision, again } => {
            let message = match core.release_admit(target, revision, again) {
                Ok(message) => message,
                Err(why) => {
                    let part = match why {
                        jig_domain_people::Refusal::Moved { now } => CallPart::Moved { task: target, now },
                        jig_domain_people::Refusal::Authority {
                            lacking: jig_domain_people::Lack::Again { required },
                            ..
                        } => CallPart::Again { task: target, required },
                        why @ (jig_domain_people::Refusal::Unknown | jig_domain_people::Refusal::Limit { .. }) => {
                            CallPart::ControlRefused(tasks::Problem {
                                task: Some(target),
                                why: if why == jig_domain_people::Refusal::Unknown {
                                    tasks::Refusal::Unknown
                                } else {
                                    tasks::Refusal::Busy
                                },
                                blocked_by: None,
                                recipe: None,
                                capacity: None,
                                deferral: None,
                            })
                        }
                        jig_domain_people::Refusal::Forgotten { .. }
                        | jig_domain_people::Refusal::NotRequester { .. }
                        | jig_domain_people::Refusal::NotAPerson { .. }
                        | jig_domain_people::Refusal::Recipe { .. }
                        | jig_domain_people::Refusal::Judged { .. }
                        | jig_domain_people::Refusal::Stale { .. }
                        | jig_domain_people::Refusal::Full { .. }
                        | jig_domain_people::Refusal::LiveTasks { .. }
                        | jig_domain_people::Refusal::Circle { .. }
                        | jig_domain_people::Refusal::Dependency { .. }
                        | jig_domain_people::Refusal::Kept { .. }
                        | jig_domain_people::Refusal::Role { .. }
                        | jig_domain_people::Refusal::Authority { .. }
                        | jig_domain_people::Refusal::Unlinked { .. }
                        | jig_domain_people::Refusal::QuestionAnswered { .. }
                        | jig_domain_people::Refusal::Concluded { .. }
                        | jig_domain_people::Refusal::Ended { .. }
                        | jig_domain_people::Refusal::Taken { .. }
                        | jig_domain_people::Refusal::NotWaiting
                        | jig_domain_people::Refusal::NoFurther
                        | jig_domain_people::Refusal::Provider
                        | jig_domain_people::Refusal::SignInRedirect { .. }
                        | jig_domain_people::Refusal::AccountMove { .. }
                        | jig_domain_people::Refusal::NoTerminal
                        | jig_domain_people::Refusal::LoginUnderWay
                        | jig_domain_people::Refusal::NotLending
                        | jig_domain_people::Refusal::NameTaken
                        | jig_domain_people::Refusal::ProgramNameReserved
                        | jig_domain_people::Refusal::NotOffered
                        | jig_domain_people::Refusal::NotWellFormed { .. }
                        | jig_domain_people::Refusal::NoEscalationHolder
                        | jig_domain_people::Refusal::Llm { .. }
                        | jig_domain_people::Refusal::Account { .. }
                        | jig_domain_people::Refusal::KeyConflict => unreachable!(
                            "shared release admission returns revision, again, unknown or arithmetic refusals"
                        ),
                    };
                    call_decision(core, &mut out, ReplyTo::new(token), key, part);
                    return out;
                }
            };
            let token = core.flights.fly_call(token, RoutedCall::Control { key, target, revised: true });
            work.push(Work::Tasks(tasks::Event::Release {
                reply_to: ReplyTo::new(token),
                by: tasks::Party::Task(key.task),
                operation: tasks::Release { task: target, revision: None, again, message },
            }));
        }
        Op::Measure { task: target, revision } => {
            if let Some(part) = measure_refusal(core, &env.limits.tasks, key.task, target, revision) {
                call_decision(core, &mut out, ReplyTo::new(token), key, part);
                return out;
            }
            let token = core.flights.fly_call(token, RoutedCall::Control { key, target, revised: true });
            work.push(Work::Tasks(tasks::Event::Measure {
                reply_to: ReplyTo::new(token),
                by: tasks::Party::Task(key.task),
                task: target,
            }));
        }
        Op::Cancel { task, reason, grace } => {
            let cancel = tasks::Cancel { task, reason, grace, message: None };
            return super::controls::control(core, work, ReplyTo::new(token), key, cancel);
        }
        Op::Amend { task: target, revision, change } => {
            let Amending::Tasks { amendment, keep_parameters } = change else { unreachable!("run amendment") };
            return named_amend(
                core,
                env,
                work,
                AgentAmend {
                    token,
                    key,
                    target,
                    revision,
                    amendment: keep_spec_parameters(core, target, *amendment, keep_parameters),
                },
                crate::routing::party::amendment_reads::Evidence::new(&env.limits.tasks),
            );
        }
        Op::DecideEscalation { task, revision, decision: choice } => {
            return named_escalation(core, env, work, Call { to: ReplyTo::new(token), key }, task, revision, choice);
        }
        Op::Withdraw { proposal } => {
            if core.tasks.proposal(key.task, proposal).is_none() {
                core.calls.handoff_call(key, CallHolder::Routed, CallHolder::DecidedProposal(proposal));
                let point = crate::loads::point::Point::Proposal { to: ReplyTo::new(token), key, proposal };
                if !crate::loads::try_point(core, &env.limits, &mut out, point) {
                    return crate::routing::party::ended::decided_proposal(
                        core,
                        ReplyTo::new(token),
                        key,
                        proposal,
                        None,
                        true,
                    );
                }
                return out;
            }
            let token = core.flights.fly_call(token, RoutedCall::Withdraw { key, proposal, moved: None });
            work.push(Work::Tasks(tasks::Event::WithdrawProposal {
                reply_to: ReplyTo::new(token),
                proposer: key.task,
                proposal,
            }));
        }
        Op::DecideProposal { proposer, proposal, decision: choice, .. } => {
            let Proposer::Task(proposer) = proposer else { unreachable!("run decides a run proposal") };
            let call = Call { to: ReplyTo::new(token), key };
            return named_proposal_decide(core, env, work, call, proposer, proposal, choice);
        }
        Op::Propose { proposed, reason, as_holder } => {
            let mut proposing = Proposing { to: ReplyTo::new(token), key, reason, as_holder };
            return match proposed {
                Proposed::Task(action) => named_propose(core, env, work, proposing, action, &mut None),
                Proposed::Batch(Batch::Tasks(batch)) => propose_batch(core, env, work, proposing, batch, None),
                Proposed::Goal { goal, priority } => {
                    proposing.as_holder = true;
                    propose_batch(core, env, work, proposing, Box::new([*goal]), Some(priority))
                }
                Proposed::Settings { .. } => unreachable!("settings use the carried set"),
                Proposed::Batch(Batch::People(_)) | Proposed::Amend { .. } => unreachable!("party proposal form"),
            };
        }
        Op::Note { entry, headline, recalled, records } => {
            super::now::write(
                core,
                env,
                work,
                &mut out,
                Call { to: ReplyTo::new(token), key },
                super::now::Write { entry, headline, change: super::now::Change::Whole { recalled }, records },
            );
        }
        Op::NoteLines { entry, headline, recalled, range, records } => {
            super::now::write(
                core,
                env,
                work,
                &mut out,
                Call { to: ReplyTo::new(token), key },
                super::now::Write { entry, headline, change: super::now::Change::Lines { recalled, range }, records },
            );
        }
        Op::EditNote { .. } => unreachable!("note deletion has its own scope check"),
        Op::AskAbove { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => unreachable!("authority checked the run operation"),
    }
    out
}

fn measure_refusal(core: &Core, limits: &tasks::Limits, by: u64, task: u64, revision: u64) -> Option<CallPart> {
    let why = match core.tasks.task(task) {
        None => tasks::Refusal::Unknown,
        Some(_) if !core.tasks.may_control_task(task, by, limits.tasks) => tasks::Refusal::Reference,
        Some(row) if !row.offers_measure() => tasks::Refusal::State,
        Some(row) => match row.phase {
            tasks::Phase::Held { why, .. } if row.revisions.hold != revision => {
                let now = crate::settings::revisions::hold_change(row.revisions.hold, why);
                return Some(CallPart::Moved { task, now });
            }
            tasks::Phase::Held { .. } => return None,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => {
                tasks::Refusal::State
            }
        },
    };
    Some(CallPart::ControlRefused(tasks::Problem {
        task: Some(task),
        why,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    }))
}

fn malformed_recording(op: &Op, limit: u32) -> bool {
    let messages = if let Op::MarkRead { messages } = op {
        if messages.is_empty() {
            return true;
        }
        messages
    } else if let Op::Note { records, .. } | Op::NoteLines { records, .. } = op {
        records
    } else {
        return false;
    };
    messages.len() > skein_lib::usize_of(limit) || messages.contains(&0)
}

fn op_tool_kind(core: &Core, by: u64, op: &Op) -> ToolKind {
    match op {
        Op::Create { .. } => ToolKind::Delegate,
        Op::MarkRead { .. } => ToolKind::MarkRead,
        Op::Message { task: target, kind: tasks::MessageKind::Answer { question }, .. } => {
            ToolKind::AnswerQuestion { target: *target, question: *question }
        }
        Op::Message { task, .. } => ToolKind::Message { target: *task },
        Op::DeferHolding { .. } => ToolKind::DeferHolding,
        Op::Defer { task, question, .. } => ToolKind::DeferQuestion { target: *task, question: *question },
        // Check the left reference first; let the tasks child name an unknown right endpoint.
        Op::Introduce { left, right } => {
            let target = if core.tasks.message_reference(by, *left) && core.tasks.task(*right).is_some() {
                *right
            } else {
                *left
            };
            ToolKind::Message { target }
        }
        Op::Subscribe { .. } | Op::Unsubscribe { .. } => ToolKind::Subscribe,
        Op::Cancel { .. } | Op::Amend { .. } | Op::Release { .. } | Op::Measure { .. } => ToolKind::Control,
        Op::DecideEscalation { .. } | Op::Withdraw { .. } | Op::DecideProposal { .. } => ToolKind::Decide,
        Op::Propose { proposed: Proposed::Settings { .. }, .. } => ToolKind::Settings,
        Op::Propose { proposed: Proposed::Batch(Batch::Tasks(batch)), as_holder, .. }
            if crate::admission::proposal_budget::proposed_gathering(batch, *as_holder).is_some() =>
        {
            ToolKind::Delegate
        }
        Op::Propose { .. } => ToolKind::Propose,
        Op::Note { entry, .. } | Op::NoteLines { entry, .. } => ToolKind::Note { scope: entry.scope.clone() },
        Op::EditNote { .. } => unreachable!("note deletion has its own scope check"),
        Op::AskAbove { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => unreachable!("authority checked the run operation"),
    }
}

pub(crate) fn route_named_answer(core: &mut Core, to: ReplyTo, key: CallKey, part: CallPart) -> Queue<Output> {
    // A translated answer can complete a reserved application call or be the
    // whole decision of a new call (for example, a refusal of its input).
    if core.calls.owner(key) == Some(CallHolder::Application) {
        return route_pending_answer(core, to, key, part);
    }
    let mut out = Queue::uncapped();
    if let Some(to) = admit_named_call(core, &mut out, to, key) {
        call_decision(core, &mut out, to, key, part);
    }
    out
}

pub(crate) fn route_pending_answer(core: &mut Core, to: ReplyTo, key: CallKey, part: CallPart) -> Queue<Output> {
    let mut out = Queue::uncapped();
    call_decision(core, &mut out, to, key, part);
    out
}

pub(crate) struct AgentAmend {
    pub(crate) token: Token,
    pub(crate) key: CallKey,
    pub(crate) target: u64,
    pub(crate) revision: u64,
    pub(crate) amendment: tasks::Amendment,
}

pub(crate) fn named_amend(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    amend: AgentAmend,
    evidence: crate::routing::party::amendment_reads::Evidence,
) -> Queue<Output> {
    let AgentAmend { token, key, target, revision, mut amendment } = amend;
    let mut out = Queue::uncapped();
    if let Some(part) = core.authorize_tool(key, ToolKind::Control) {
        call_decision(core, &mut out, ReplyTo::new(token), key, part);
        return out;
    }
    if let Some(next) = crate::routing::party::amendment_reads::missing(
        core,
        &env.limits.tasks,
        tasks::Party::Task(key.task),
        target,
        amendment.dependencies.as_deref(),
        &evidence,
    ) {
        super::results::wait(
            core,
            work,
            &mut out,
            next,
            crate::routing::party::amendment_reads::AmendmentRead {
                replay: crate::routing::party::amendment_reads::Replay::Agent {
                    token,
                    key,
                    target,
                    revision,
                    amendment,
                },
                evidence,
            },
        );
        return out;
    }
    core.keep_models(target, &mut amendment);
    let stop_run = match core.task_amend_admit(key.task, target, &amendment, env.limits.tasks.depth, &env.limits.tasks)
    {
        Ok(stop_run) => stop_run,
        Err(crate::TaskAmendDenied::Refused { task, why }) => {
            call_decision(
                core,
                &mut out,
                ReplyTo::new(token),
                key,
                CallPart::ControlRefused(tasks::Problem {
                    task: Some(task),
                    why,
                    blocked_by: None,
                    recipe: None,
                    capacity: None,
                    deferral: None,
                }),
            );
            return out;
        }
        Err(crate::TaskAmendDenied::Denied(answer)) => {
            call_decision(core, &mut out, ReplyTo::new(token), key, CallPart::ControlDenied { answer });
            return out;
        }
    };
    let moved = match core.party_amend_revision(target, revision, &amendment) {
        Ok(()) => None,
        Err(jig_domain_people::Refusal::Moved { now }) => Some(now),
        Err(_) => unreachable!("admitted amendment target exists"),
    };
    if let Some(now) = moved {
        call_decision(core, &mut out, ReplyTo::new(token), key, CallPart::Moved { task: target, now });
        return out;
    }
    let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        call_decision(
            core,
            &mut out,
            ReplyTo::new(token),
            key,
            CallPart::ControlRefused(tasks::Problem {
                task: Some(target),
                why: tasks::Refusal::Busy,
                blocked_by: None,
                recipe: None,
                capacity: None,
                deferral: None,
            }),
        );
        return out;
    };
    let (funder, revised) = match core.tasks.task(target) {
        Some(current) => (crate::routing::task_amendment_funder(core, key.task, current, &amendment), true),
        None => (None, false),
    };
    let token = core.flights.fly_call(token, RoutedCall::Control { key, target, revised });
    work.push(Work::Tasks(tasks::Event::Amend {
        reads_project: false,
        operation: tasks::Amend { funder, task: target, message, stop_run, amendment: Box::new(amendment) },
        places: evidence.places.into_boxed(),
        reply_to: ReplyTo::new(token),
        by: tasks::Party::Task(key.task),
    }));
    out
}

/// Resolve host omission before the whole amendment is admitted (domain/tasks/changes.md).
fn keep_spec_parameters(core: &Core, target: u64, mut amendment: tasks::Amendment, keep: bool) -> tasks::Amendment {
    if keep
        && let Some(spec) = &mut amendment.spec
        && let Some(current) = core.tasks.task(target)
    {
        spec.parameters.clone_from(&current.spec.parameters);
    }
    amendment
}
