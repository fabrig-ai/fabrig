//! Whole procedure-step admission and the connector's same-decision outcome.
use crate::engine::Request;
use crate::routing::flight::Kind;
use crate::{Core, Limits, Output, ProcedureStep, RunWait};
use alloc::boxed::Box;
use jig_domain_contract::{
    self as contract,
    ops::{Amending, Op, Proposed, QuestionContext, Refused, Why},
    procedures::{Ask, message_parts},
};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};

pub(crate) struct ProcedureCall {
    pub(crate) task: u64,
    pub(crate) step: u64,
    pub(crate) connector: u16,
}

pub(crate) fn problem(task: u64, why: tasks::Refusal) -> Why {
    Why::Problem(tasks::Problem {
        task: Some(task),
        why,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    })
}

pub(crate) fn refused(core: &Core, task: u64, step: u64, why: Why) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if let Some(row) = core.tasks.task(task)
        && let tasks::Executor::Procedure { connector, .. } = row.executor()
    {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Procedures(Ask::StepRefused {
                task,
                step,
                why: Refused { at: None, why },
                context: core.tasks.run_context(task),
            }),
        )));
    }
    out
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
pub(crate) fn parts(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    step: &ProcedureStep,
) -> Result<tasks::ProcedureDecision, Why> {
    let amendments = amendments(core, env, task, &step.ops)?;
    let mut messages = List::with_capacity(env.limits.tasks.batch.saturating_add(env.limits.tasks.inbox_messages));
    let mut ordinary = 0_u32;
    if core.tasks.task(task).is_none() {
        return Err(problem(task, tasks::Refusal::Unknown));
    }
    for op in &step.ops {
        let Some((target, kind, words, relays)) = message_parts(op) else { continue };
        let answers = if let tasks::MessageKind::Answer { question } = kind {
            core.tasks.question_answer_reference(target, task, *question)
        } else {
            false
        };
        if !answers && !core.tasks.message_reference(task, target) {
            return Err(problem(target, tasks::Refusal::Reference));
        }
        ordinary = ordinary.saturating_add(1);
        if ordinary > env.limits.tasks.batch {
            return Err(problem(task, tasks::Refusal::Batch));
        }
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        let word = procedure_word(task, number, env.wall, kind.clone(), skein_lib::bytes::copy_of(words));
        let mut part = tasks::ProcedureMessage::ordinary(tasks::Message { task: target, word });
        part.relays = relays;
        messages.push(part).expect("ordinary messages are bounded by the batch limit");
    }
    for notice in &step.notices {
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        let word = procedure_word(task, number, env.wall, tasks::MessageKind::Words, notice.words.clone());
        if messages
            .push(tasks::ProcedureMessage {
                notice: Some(notice.question),
                message: tasks::Message { task: notice.target, word },
                answering_person: None,
                relays: None,
            })
            .is_err()
        {
            return Err(problem(task, tasks::Refusal::Batch));
        }
    }
    Ok(tasks::ProcedureDecision {
        words: step.words.clone(),
        batch: Box::new([]),
        card: step.card.clone(),
        amendments,
        cancels: cancels(core, env, &step.ops)?,
        messages: messages.into_boxed(),
        proposals: proposals(core, env, task, &step.ops)?,
        started_from: step.started_from.clone(),
        end: step.end.clone(),
    })
}

fn procedure_word(
    task: u64,
    number: u64,
    at: skein_lib::Wall,
    kind: tasks::MessageKind,
    words: Box<[u8]>,
) -> tasks::Word {
    tasks::Word {
        forced: false,
        number,
        from: tasks::Party::Task(task),
        kind,
        words,
        at,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

pub(crate) fn apply(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: skein_lib::ReplyTo,
    task: u64,
    step: u64,
    read: Option<u64>,
    mut decision: tasks::ProcedureDecision,
) -> Queue<Output> {
    let token = reply_to.into_token();
    let Some(row) = core.tasks.task(task) else {
        drop(core.flights.land_kind(token, Kind::ProcedureStep));
        return Queue::uncapped();
    };
    let passed = match route_messages(core, env, row.project, &mut decision.messages) {
        Ok(passed) => passed,
        Err(problem) => {
            drop(core.flights.land_kind(token, Kind::ProcedureStep));
            return refused(core, task, step, Why::Problem(problem));
        }
    };
    let bindings = match core.bind_batch(&env.limits, Some(task), &decision.batch, None) {
        Ok(bindings) => bindings,
        Err(problem) => {
            drop(core.flights.land_kind(token, Kind::ProcedureStep));
            return refused(core, task, step, Why::Problem(problem));
        }
    };
    let mut amended = List::with_capacity(env.limits.tasks.batch);
    for part in &decision.amendments {
        if !amended.as_slice().contains(&part.task) {
            amended.push(part.task).expect("amendments bounded");
        }
    }
    let owner = core.tasks.executor(task);
    let card_number = if decision.card.is_some() { core.counters.deployment().tasks.checked_add(1) } else { None };
    let mut child = Queue::uncapped();
    let event = tasks::Event::Procedure {
        reads_project: core.task_reads_project(task),
        reply_to: skein_lib::ReplyTo::new(token),
        task,
        step,
        read,
        decision,
    };
    tasks::step_with_procedure_card(
        &mut core.tasks,
        &env.with(env.limits.tasks),
        event,
        &bindings,
        card_number,
        &mut child,
    );
    let (refusal, questions) = take_outcome(&mut child);
    let mut made: Box<[u64]> = Box::new([]);
    let mut revisions: Box<[(u64, u64)]> = Box::new([]);
    if refusal.is_none() {
        for request in &child {
            if let tasks::Request::Made { tasks, .. } = request {
                made.clone_from(tasks);
                break;
            }
        }
        if let Some(number) = card_number {
            assert!(made.last() == Some(&number), "the card follows the batch");
            assert!(crate::fresh(&mut core.counters, crate::Family::Task) == Some(number), "card number preflighted");
        }
        revisions = step_revisions(core, &made, amended.as_slice());
    }
    let mut out = crate::routing::task::tag_task_outputs(core, env, child);
    let mut later = defer_step_followups(&mut out);
    if let Some(why) = refusal {
        drop(core.flights.land_kind(token, Kind::ProcedureStep));
        let mut refused = refused(core, task, step, why);
        for _ in 0..refused.len() {
            out.push(refused.pop().expect("procedure refusal output"));
        }
    } else if let Some(tasks::Executor::Procedure { connector, .. }) = owner {
        let tasks = made;
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Procedures(Ask::StepMade {
                task,
                step,
                first: tasks.first().copied(),
                no_account: no_account(core, &tasks),
                tasks,
                questions,
                revisions,
                context: core.tasks.run_context(task),
                passed,
            }),
        )));
    }
    for _ in 0..later.len() {
        out.push(later.pop().expect("deferred step output count"));
    }
    out
}

fn step_revisions(core: &Core, made: &[u64], amended: &[u64]) -> Box<[(u64, u64)]> {
    let size = u32::try_from(made.len().saturating_add(amended.len())).expect("bounded step revision room");
    let mut revisions = List::with_capacity(size);
    for &number in made {
        let spec = core.tasks.task(number).expect("made task").revisions.spec;
        revisions.push((number, spec)).expect("made revisions bounded");
    }
    for &number in amended {
        if !made.contains(&number) {
            let spec = core.tasks.task(number).expect("amended task").revisions.spec;
            revisions.push((number, spec)).expect("amended revisions bounded");
        }
    }
    revisions.into_boxed()
}

fn no_account(core: &Core, made: &[u64]) -> Box<[u64]> {
    let mut waiting = List::with_capacity(u32::try_from(made.len()).expect("step batch bound"));
    for &task in made {
        if let Some(tasks::Executor::Agent { .. }) = core.tasks.executor(task)
            && let Err(RunWait::Account { account: None, .. }) = core.run_choice(task)
        {
            waiting.push(task).expect("at most one wait per made task");
        }
    }
    waiting.into_boxed()
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn route_messages(
    core: &Core,
    env: &Env<Limits>,
    project: u32,
    messages: &mut [tasks::ProcedureMessage],
) -> Result<Box<[(u32, tasks::Party)]>, tasks::Problem> {
    let mut passed = List::with_capacity(env.limits.tasks.batch);
    for (at, part) in messages.iter_mut().enumerate() {
        if part.notice.is_some() {
            continue;
        }
        if let Err(why) = crate::admission::messages::route(core, env.limits.tasks.depth, project, &mut part.message) {
            return Err(tasks::Problem::new(Some(part.message.task), why));
        }
        part.answering_person = crate::routing::task::conversation_question(core, &part.message);
        if let Some(mark) = part.message.word.passed {
            let at = u32::try_from(at).expect("bounded step messages");
            let reader = crate::admission::messages::reader(core, part.message.task, mark);
            passed.push((at, reader)).expect("ordinary step messages are bounded");
        }
    }
    Ok(passed.into_boxed())
}

fn take_outcome(child: &mut Queue<tasks::Request>) -> (Option<Why>, Box<[QuestionContext]>) {
    for request in child.iter() {
        if let tasks::Request::ProcedureRefused { .. } | tasks::Request::ProcedureQuestions { .. } = request {
            return drain_outcome(child);
        }
    }
    (None, Box::new([]))
}

fn drain_outcome(child: &mut Queue<tasks::Request>) -> (Option<Why>, Box<[QuestionContext]>) {
    let mut refusal = None;
    let mut credits: Box<[QuestionContext]> = Box::new([]);
    for _ in 0..child.len() {
        let request = child.pop().expect("task output count");
        if let tasks::Request::ProcedureRefused { problem, .. } = request {
            refusal = Some(Why::Problem(problem));
        } else if let tasks::Request::ProcedureQuestions { questions } = request {
            credits = questions;
        } else {
            child.push(request);
        }
    }
    (refusal, credits)
}

fn after_outcome(output: &Output) -> bool {
    if let Output::Port(Request::Ask(
        _,
        contract::Ask::Procedures(
            Ask::Made { .. }
            | Ask::Messaged { .. }
            | Ask::Held { .. }
            | Ask::Released { .. }
            | Ask::Closing { .. }
            | Ask::Ended { .. }
            | Ask::Restored { .. }
            | Ask::WaitsChanged { .. },
        ),
    )) = output
    {
        return true;
    }
    output.is_now()
}

fn defer_step_followups(out: &mut Queue<Output>) -> Queue<Output> {
    // The step outcome follows its writes, but precedes lifecycle notices and retained wakes.
    for request in out.iter() {
        if after_outcome(request) {
            return partition_followups(out);
        }
    }
    Queue::uncapped()
}

fn partition_followups(out: &mut Queue<Output>) -> Queue<Output> {
    let mut later = Queue::uncapped();
    for _ in 0..out.len() {
        let request = out.pop().expect("routed step count");
        if after_outcome(&request) {
            later.push(request);
        } else {
            out.push(request);
        }
    }
    later
}

pub(crate) fn append_problem(core: &Core, task: u64, step: u64, problem: tasks::Problem, out: &mut Queue<Output>) {
    let mut requests = refused(core, task, step, Why::Problem(problem));
    for _ in 0..requests.len() {
        if let Some(ask @ Output::Port(Request::Ask(..))) = requests.pop() {
            out.push(ask);
        }
    }
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn proposals(core: &mut Core, env: &Env<Limits>, task: u64, ops: &[Op]) -> Result<Box<[tasks::Proposal]>, Why> {
    let Some(context) = core.tasks.delegation(task) else { return Err(problem(task, tasks::Refusal::Unknown)) };
    let mut proposed = None;
    for op in ops {
        let Op::Propose { proposed: Proposed::Task(action), reason, .. } = op else { continue };
        if proposed.replace((action, reason)).is_some() {
            return Err(problem(task, tasks::Refusal::Busy));
        }
    }
    let mut proposals = List::with_capacity(1);
    if let Some((action, reason)) = proposed {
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
                reason: reason.clone(),
                as_holder: false,
                state: tasks::ProposalState::Pending { holder, since: env.wall, holding: None },
            })
            .expect("one proposal per step");
    }
    Ok(proposals.into_boxed())
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn cancels(core: &mut Core, env: &Env<Limits>, ops: &[Op]) -> Result<Box<[tasks::Cancel]>, Why> {
    let mut cancels = List::with_capacity(env.limits.tasks.batch);
    for op in ops {
        let Op::Cancel { task, reason, grace } = op else { continue };
        let message = if grace.is_some() {
            let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                return Err(problem(*task, tasks::Refusal::Busy));
            };
            Some(message)
        } else {
            None
        };
        if cancels.push(tasks::Cancel { task: *task, reason: reason.clone(), grace: *grace, message }).is_err() {
            return Err(problem(*task, tasks::Refusal::Batch));
        }
    }
    Ok(cancels.into_boxed())
}

#[expect(clippy::result_large_err, reason = "step refusals retain exact owner diagnostics")]
fn amendments(core: &mut Core, env: &Env<Limits>, task: u64, ops: &[Op]) -> Result<Box<[tasks::Amend]>, Why> {
    let mut amendments = List::with_capacity(env.limits.tasks.batch);
    for op in ops {
        let Op::Amend { task: target, revision, change: Amending::Tasks { amendment, .. } } = op else { continue };
        let mut amendment = amendment.clone();
        core.keep_models(*target, &mut amendment);
        let stop_run = match core.task_amend_admit(task, *target, &amendment, env.limits.tasks.depth, &env.limits.tasks)
        {
            Ok(stop_run) => stop_run,
            Err(crate::TaskAmendDenied::Refused { task, why }) => return Err(problem(task, why)),
            Err(crate::TaskAmendDenied::Denied(answer)) => {
                return Err(Why::Denied { answer, findings: Box::new([]) });
            }
        };
        if let Err(jig_domain_people::Refusal::Moved { now }) =
            core.party_amend_revision(*target, *revision, &amendment)
        {
            return Err(Why::Moved { task: *target, now });
        }
        let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            return Err(problem(task, tasks::Refusal::Busy));
        };
        let funder = match core.tasks.task(*target) {
            Some(current) => {
                crate::routing::amendment_funder(core, &current.authority, &amendment, tasks::Funder::Task(task))
            }
            None => None,
        };
        if amendments.push(tasks::Amend { funder, task: *target, message, stop_run, amendment }).is_err() {
            return Err(problem(task, tasks::Refusal::Batch));
        }
    }
    Ok(amendments.into_boxed())
}
