//! Whole procedure-step admission and the connector's same-decision outcome.
use crate::vocabulary::connector_ask;
use crate::{Core, Limits, ProcedureStep, Request, StepEnd, StepRefusal};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};

pub(crate) struct ProcedureCall {
    pub(crate) task: u64,
    pub(crate) step: u64,
    pub(crate) connector: u16,
}

pub(crate) fn problem(task: u64, why: tasks::Refusal) -> StepRefusal {
    StepRefusal::Refused(tasks::Problem { task: Some(task), why, blocked_by: None, recipe: None, capacity: None })
}

pub(crate) fn refused(core: &Core, task: u64, step: u64, why: StepRefusal) -> Queue<Request> {
    let mut out = Queue::uncapped();
    if let Some(row) = core.tasks.task(task)
        && let tasks::Executor::Procedure { connector, .. } = row.executor
    {
        out.push(connector_ask(
            connector,
            contract::Ask::Procedures(contract::procedures::Ask::StepRefused { task, step, why }),
        ));
    }
    out
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
pub(crate) fn parts(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    step: &ProcedureStep,
) -> Result<tasks::ProcedureDecision, StepRefusal> {
    let amendments = amendments(core, env, task, &step.amendments)?;
    let mut messages = List::with_capacity(env.limits.tasks.batch.saturating_add(env.limits.tasks.inbox_messages));
    let mut ordinary = 0_u32;
    let Some(row) = core.tasks.task(task) else { return Err(problem(task, tasks::Refusal::Unknown)) };
    for part in &step.messages {
        if part.notice.is_none() {
            if row.requester != tasks::Party::Task(part.target)
                && !row.delegates.contains(&part.target)
                && !row.references.contains(&part.target)
            {
                return Err(problem(part.target, tasks::Refusal::Reference));
            }
            ordinary = ordinary.saturating_add(1);
            if ordinary > env.limits.tasks.batch {
                return Err(problem(task, tasks::Refusal::Batch));
            }
        }
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        if messages
            .push(tasks::ProcedureMessage {
                notice: part.notice,
                message: tasks::Message {
                    task: part.target,
                    word: tasks::Word {
                        number,
                        from: tasks::Party::Task(task),
                        kind: part.kind.clone(),
                        words: part.words.clone(),
                        at: env.wall,
                        hits: 1,
                        eligible: true,
                    },
                },
            })
            .is_err()
        {
            return Err(problem(task, tasks::Refusal::Batch));
        }
    }
    let end = match &step.end {
        StepEnd::Wait => tasks::ProcedureEnd::Wait,
        StepEnd::Hold(why) => tasks::ProcedureEnd::Hold(*why),
        StepEnd::HoldFrom { why, source } => tasks::ProcedureEnd::HoldFrom { why: *why, source: source.clone() },
        StepEnd::Result(result) => tasks::ProcedureEnd::Result(result.clone()),
    };
    Ok(tasks::ProcedureDecision {
        words: step.words.clone(),
        batch: Box::new([]),
        amendments,
        cancels: cancels(core, env, &step.cancels)?,
        messages: messages.into_boxed(),
        proposals: proposals(core, env, task, &step.proposals)?,
        started_from: step.started_from.clone(),
        end,
    })
}

pub(crate) fn apply(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: skein_lib::ReplyTo,
    task: u64,
    step: u64,
    read: Option<u64>,
    decision: tasks::ProcedureDecision,
) -> Queue<Request> {
    let token = reply_to.into_token();
    let bindings = match core.bind_batch(&env.limits, Some(task), &decision.batch, None) {
        Ok(bindings) => bindings,
        Err(problem) => {
            drop(core.land(token));
            return refused(core, task, step, StepRefusal::Refused(problem));
        }
    };
    let mut revised = List::with_capacity(env.limits.tasks.batch.checked_mul(2).expect("step revision room"));
    let mut first = None;
    for member in &decision.batch {
        if first.is_none() {
            first = Some(member.number);
        }
        revised.push(member.number).expect("batch bounded");
    }
    for part in &decision.amendments {
        if !revised.as_slice().contains(&part.task) {
            revised.push(part.task).expect("amendments bounded");
        }
    }
    let mut child = Queue::uncapped();
    crate::routing::step::step_tasks_with_charters(
        core,
        env,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: skein_lib::ReplyTo::new(token),
            task,
            step,
            read,
            decision,
        },
        &bindings,
        &mut child,
    );
    let refusal = take_refusal(&mut child);
    let mut out = crate::routing::task::tag_task_outputs(core, env, child);
    if let Some(why) = refusal {
        drop(core.land(token));
        let mut refused = refused(core, task, step, why);
        for _ in 0..refused.len() {
            let request = refused.pop().expect("procedure refusal output");
            out.push(request);
        }
        return out;
    }
    let mut later = defer_immediate(&mut out);
    let mut revisions = List::with_capacity(revised.capacity());
    for number in revised.into_boxed() {
        revisions
            .push((number, core.tasks.task(number).expect("made or amended task").revisions.spec))
            .expect("revision room");
    }
    if let Some(row) = core.tasks.task(task)
        && let tasks::Executor::Procedure { connector, .. } = row.executor
    {
        out.push(connector_ask(
            connector,
            contract::Ask::Procedures(contract::procedures::Ask::StepMade {
                task,
                step,
                first,
                revisions: revisions.into_boxed(),
            }),
        ));
    }
    // The connector records the admitted batch before a retained wake can
    // activate its next step against that connector's state.
    for _ in 0..later.len() {
        out.push(later.pop().expect("deferred immediate output count"));
    }
    out
}

fn take_refusal(child: &mut Queue<tasks::Request>) -> Option<StepRefusal> {
    // Accepted steps need no second queue of task writes.
    for request in child.iter() {
        if let tasks::Request::ProcedureRefused { .. } = request {
            return drain_refusal(child);
        }
    }
    None
}

fn drain_refusal(child: &mut Queue<tasks::Request>) -> Option<StepRefusal> {
    let mut refusal = None;
    for _ in 0..child.len() {
        let request = child.pop().expect("task output count");
        if let tasks::Request::ProcedureRefused { problem, .. } = request {
            refusal = Some(StepRefusal::Refused(problem));
        } else {
            child.push(request);
        }
    }
    refusal
}

fn defer_immediate(out: &mut Queue<Request>) -> Queue<Request> {
    let mut later = Queue::uncapped();
    // Keep the routed output in place when no event has to follow StepMade.
    let mut defer = false;
    for request in out.iter() {
        if let Request::Now(_) = request {
            defer = true;
            break;
        }
    }
    if defer {
        for _ in 0..out.len() {
            let request = out.pop().expect("routed step count");
            match request {
                Request::Now(now) => later.push(Request::Now(now)),
                Request::Write(_) | Request::Ask { .. } | Request::Held(_) | Request::ProjectMade { .. } => {
                    out.push(request);
                }
            }
        }
    }
    later
}

pub(crate) fn append_problem(core: &Core, task: u64, step: u64, problem: tasks::Problem, out: &mut Queue<Request>) {
    let mut requests = refused(core, task, step, StepRefusal::Refused(problem));
    for _ in 0..requests.len() {
        if let Some(Request::Ask { connector, ask }) = requests.pop() {
            out.push(Request::Ask { connector, ask });
        }
    }
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn proposals(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    actions: &[tasks::ProposalAction],
) -> Result<Box<[tasks::Proposal]>, StepRefusal> {
    let Some(context) = core.tasks.delegation(task) else { return Err(problem(task, tasks::Refusal::Unknown)) };
    if actions.len() > 1 {
        return Err(problem(task, tasks::Refusal::Busy));
    }
    let mut proposals = List::with_capacity(1);
    for action in actions {
        let mut action = action.clone();
        core.keep_proposal_models(task, &mut action);
        match &action {
            tasks::ProposalAction::Batch(_)
            | tasks::ProposalAction::Amend { .. }
            | tasks::ProposalAction::Widen { .. } => {}
            tasks::ProposalAction::Settings { .. }
            | tasks::ProposalAction::Effect { .. }
            | tasks::ProposalAction::ProcedureEffect { .. }
            | tasks::ProposalAction::ReleasePlaced { .. }
            | tasks::ProposalAction::Release { .. } => {
                return Err(problem(task, tasks::Refusal::Unproposable));
            }
        }
        if let tasks::ProposalAction::Amend { amendment, .. } = &action
            && (amendment.authority.is_none() || amendment.release.is_some())
        {
            return Err(problem(task, tasks::Refusal::AuthorityShape));
        }
        if let Err(why) = core.proposal_admit_action(context.project, &action, env.wall) {
            return Err(problem(task, why));
        }
        let Some(holder) = core.proposal_holder(&env.limits, task, &action, false, None, env.wall) else {
            return Err(problem(task, tasks::Refusal::Reference));
        };
        if !crate::acts::bounds::proposal_has_recipient(core, holder) {
            return Err(problem(task, tasks::Refusal::Unproposable));
        }
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        proposals
            .push(tasks::Proposal {
                number,
                proposer: task,
                project: context.project,
                action,
                reason: Box::new([]),
                as_holder: false,
                state: tasks::ProposalState::Pending { holder, since: env.wall },
            })
            .expect("one proposal per step");
    }
    Ok(proposals.into_boxed())
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn cancels(
    core: &mut Core,
    env: &Env<Limits>,
    parts: &[crate::StepCancel],
) -> Result<Box<[tasks::Cancel]>, StepRefusal> {
    let mut cancels = List::with_capacity(env.limits.tasks.batch);
    for part in parts {
        let message = if part.grace.is_some() {
            let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                return Err(problem(part.task, tasks::Refusal::Busy));
            };
            Some(message)
        } else {
            None
        };
        if cancels
            .push(tasks::Cancel { task: part.task, reason: part.reason.clone(), grace: part.grace, message })
            .is_err()
        {
            return Err(problem(part.task, tasks::Refusal::Batch));
        }
    }
    Ok(cancels.into_boxed())
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn amendments(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    parts: &[crate::StepAmendment],
) -> Result<Box<[tasks::Amend]>, StepRefusal> {
    let mut amendments = List::with_capacity(env.limits.tasks.batch);
    for part in parts {
        let mut amendment = part.amendment.clone();
        core.keep_models(part.task, &mut amendment);
        let stop_run =
            match core.task_amend_admit(task, part.task, &amendment, env.limits.tasks.depth, &env.limits.tasks) {
                Ok(stop_run) => stop_run,
                Err(crate::TaskAmendDenied::Refused { task, why }) => return Err(problem(task, why)),
                Err(crate::TaskAmendDenied::Denied(answer)) => {
                    return Err(StepRefusal::Denied { answer, findings: Box::new([]) });
                }
            };
        if let Err(jig_domain_people::Refusal::Moved { now }) =
            core.party_amend_revision(part.task, part.revision, &amendment)
        {
            return Err(StepRefusal::Moved { task: part.task, now });
        }
        let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        let current = core.tasks.task(part.task).expect("amend admission found target");
        let funder = crate::routing::amendment_funder(core, &current.authority, &amendment, tasks::Funder::Task(task));
        if amendments
            .push(tasks::Amend { funder, task: part.task, message, stop_run, amendment: Box::new(amendment) })
            .is_err()
        {
            return Err(problem(task, tasks::Refusal::Batch));
        }
    }
    Ok(amendments.into_boxed())
}
