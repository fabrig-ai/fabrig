//! Fenced procedure decisions at the tasks hub (domain/tasks/lifecycle.md, section 3, and domain/tasks/lifecycle-endings.md, section 1, and domain/tasks/messages.md, section 2).
//! The owner keeps procedure state and chooses a step; tasks keeps only the
//! executor identity, live topology, result contract and the step's offered inbox fence. It never
//! knows connector facts or effects. A due step may make one whole batch,
//! finish after its delegates, hold, or wait for changed facts.
#![expect(clippy::result_large_err, reason = "bounded owner refusal carries exact capacity diagnostics inline")]
use crate::domain::{Domain, make_admitted, publish, record, task_mut};
use crate::{Active, Closing, Executor, Limits, Party, Phase, ProcedureDecision, Refusal, Request, Stage, StepEnd};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, ReplyTo};

#[expect(
    clippy::too_many_arguments,
    reason = "step admission carries the procedure fence and the core's current reading judgment"
)]
pub(crate) fn stepped(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    number: u64,
    (step, read): (u64, Option<u64>),
    mut decision: ProcedureDecision,
    reads_project: bool,
    (bindings, card_number): (&[Option<crate::CharterBinding>], Option<u64>),
    out: &mut Queue<Request>,
) {
    if let Err(problem) = fence(domain, number, step, read) {
        return out.push(Request::ProcedureRefused { task: number, step, problem });
    }
    task_mut(domain, number)
        .expect("fenced procedure")
        .record
        .procedure_mut()
        .expect("procedure step fenced")
        .room_wait = None;
    let card = match prepare_card(domain, &env.limits, number, card_number, &mut decision) {
        Ok(card) => card,
        Err(problem) => return out.push(Request::ProcedureRefused { task: number, step, problem }),
    };
    let checked = match check(domain, env, number, step, read, &decision, reads_project, (bindings, card)) {
        Ok(checked) => checked,
        Err(problem) => {
            if let Some(room) = crate::freeing_count(&problem) {
                crate::room::wait(domain, env, number, room, out);
            }
            return out.push(Request::ProcedureRefused { task: number, step, problem });
        }
    };
    crate::inbox::keep_refusals(domain, number, &[]);
    if let Some(read) = read {
        crate::questions::holdings::take(domain, number, read, None, step, env.wall);
        crate::decision_holdings::take(domain, number, read, None, step, env.wall);
    }
    let live = task_mut(domain, number).expect("procedure step preflighted");
    if let Some(started_from) = checked.started_from {
        live.record.procedure_mut().expect("procedure step fenced").started_from = started_from;
    }
    if let Some(words) = decision.words {
        live.record.spec.words = words;
    }
    live.record.attempt = step;
    crate::inbox::take(&mut live.record, read, None, None);
    live.procedure_offered = None;
    let woken = live.procedure_woken;
    live.procedure_woken = false;
    live.record.phase = Phase::Active(Active::Idle);
    for release in checked.released {
        crate::notice_room::give_back(domain, &env.limits, release.target, release.credit);
    }
    let origin = match card {
        Some(card) => crate::MakeOrigin::ProcedureCard { number: card.number },
        None => crate::MakeOrigin::Ordinary(None),
    };
    let numbers = if decision.batch.is_empty() {
        None
    } else {
        Some(make_admitted(domain, env, Party::Task(number), origin, decision.batch, bindings, out))
    };
    apply_parts(domain, env, number, checked.plans, out);
    if let Some(card) = card {
        crate::cards::link_step(domain, env, number, card.number, card.link, out);
    }
    end_step(domain, env, number, decision.end, out);
    // The owner records this step before a retained wake offers another one.
    match numbers {
        Some(tasks) => out.push(Request::Made { reply_to: to, tasks }),
        None => out.push(Request::Done { reply_to: to }),
    }
    crate::wake::after_step(domain, env, number, out);
    let idle = match record(domain, number) {
        Some(row) => row.phase == Phase::Active(Active::Idle),
        None => false,
    };
    if woken && idle {
        crate::domain::wake_procedure(domain, env, number, out);
    }
}

#[derive(Clone, Copy)]
struct PreparedCard {
    number: u64,
    link: crate::CardLink,
}

fn prepare_card(
    domain: &Domain,
    limits: &Limits,
    task: u64,
    number: Option<u64>,
    decision: &mut ProcedureDecision,
) -> Result<Option<PreparedCard>, crate::Problem> {
    let Some(card) = decision.card.take() else { return Ok(None) };
    let parent = record(domain, task).expect("step task fenced");
    let Party::Person(person) = parent.requester else { return Err(problem(task, Refusal::Reference)) };
    let number = number.ok_or(problem(task, Refusal::Busy))?;
    let mut batch = List::with_capacity(limits.batch.saturating_add(1));
    let ordinary = core::mem::replace(&mut decision.batch, Box::new([]));
    if ordinary.len() > skein_lib::usize_of(limits.batch) {
        return Err(problem(task, Refusal::Batch));
    }
    for member in ordinary {
        batch.push(member).expect("bounded step batch");
    }
    batch.push(crate::cards::member(parent, person, number, card.words)).expect("one card apart from the batch");
    decision.batch = batch.into_boxed();
    Ok(Some(PreparedCard { number, link: crate::CardLink { asker: card.asker, question: card.question } }))
}

fn apply_parts(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    plans: Box<[crate::compound::Plan]>,
    out: &mut Queue<Request>,
) {
    let mut questions = List::with_capacity(env.limits.batch);
    for plan in plans {
        let question = match &plan {
            crate::compound::Plan::Message(message) if message.asked_by == Some(number) => {
                Some(message.prepared.word.number)
            }
            crate::compound::Plan::Message(_)
            | crate::compound::Plan::Cancel(_)
            | crate::compound::Plan::Amend(_)
            | crate::compound::Plan::Proposal(_)
            | crate::compound::Plan::Move { .. }
            | crate::compound::Plan::Release(_)
            | crate::compound::Plan::Stop(_) => None,
        };
        crate::compound::apply(domain, env, Party::Task(number), plan, out);
        if let Some(question) = question {
            let credit = crate::deferrals::credit(domain, number, question).expect("admitted question kept its credit");
            questions.push(credit.context()).expect("questions are ordinary messages within the batch limit");
        }
    }
    if !questions.is_empty() {
        out.push(Request::ProcedureQuestions { questions: questions.into_boxed() });
    }
}

fn fence(domain: &Domain, number: u64, step: u64, read: Option<u64>) -> Result<(), crate::Problem> {
    if !domain.ready() {
        return Err(problem(number, Refusal::NotReady));
    }
    let task = record(domain, number).ok_or(problem(number, Refusal::Unknown))?;
    match task.executor() {
        Executor::Procedure { .. } => {}
        Executor::Agent { .. } | Executor::Person(_) | Executor::Job { .. } => {
            return Err(problem(number, Refusal::Executor));
        }
    }
    if crate::gathering::executor(task.executor())
        || task.phase != Phase::Active(Active::Due)
        || task.attempt.checked_add(1) != Some(step)
    {
        return Err(problem(number, Refusal::Attempt));
    }
    if read != domain.procedure_offered(number) {
        return Err(problem(number, Refusal::Read));
    }
    Ok(())
}

fn problem(task: u64, why: Refusal) -> crate::Problem {
    crate::Problem { task: Some(task), why, blocked_by: None, recipe: None, capacity: None, deferral: None }
}

struct Checked {
    plans: Box<[crate::compound::Plan]>,
    released: Box<[crate::notice_room::Release]>,
    started_from: Option<Box<[u64]>>,
}

#[expect(clippy::too_many_arguments, reason = "the checked step receives its charter bindings")]
fn check(
    domain: &Domain,
    env: &Env<Limits>,
    number: u64,
    step: u64,
    read: Option<u64>,
    decision: &ProcedureDecision,
    reads_project: bool,
    (bindings, card): (&[Option<crate::CharterBinding>], Option<PreparedCard>),
) -> Result<Checked, crate::Problem> {
    let task = record(domain, number).expect("step task checked");
    check_words(task, &env.limits, decision.words.as_deref())?;
    check_shape(&env.limits, number, decision)?;
    let released = match crate::notice_room::check_step(domain, &env.limits, task, read, &decision.messages) {
        Ok(released) => released,
        Err(target) => return Err(problem(target, Refusal::Read)),
    };
    if let StepEnd::Result(result) = &decision.end {
        let end = crate::End::Finished { result: result.clone(), cancel_delegates: false };
        if crate::run::ends::kept(domain, number).parks(&end) {
            return Err(domain.waiting_effect_problem(number).expect("kept task names its reason"));
        }
        if !task.delegates.is_empty() || !decision.batch.is_empty() {
            return Err(crate::Problem::live_delegates(number, &task.delegates));
        }
        if !crate::run::valid_result(&task.contract, result, &env.limits) {
            return Err(problem(number, Refusal::Contract));
        }
    }
    if !decision.batch.is_empty() {
        let card = match card {
            Some(card) => Some(card.number),
            None => None,
        };
        crate::batch::check_step(
            domain,
            &env.limits,
            Party::Task(number),
            &decision.batch,
            reads_project,
            bindings,
            card,
        )?;
    }
    let started_from = started_from(task, &env.limits, &decision.started_from)?;
    // The fence, batch, result, and notice claims have all been checked. Only
    // the other parts consult the projected task after that batch and read.
    if decision.amendments.is_empty()
        && decision.messages.is_empty()
        && decision.proposals.is_empty()
        && decision.cancels.is_empty()
    {
        return Ok(Checked { plans: Box::new([]), released, started_from });
    }
    let parts = env.limits.batch.saturating_mul(3).saturating_add(1).saturating_add(env.limits.inbox_messages);
    let bound = env.limits.tasks.max(parts);
    let mut staged = crate::compound::Staged::new(bound);
    let mut parent = task.clone();
    if let Some(marks) = &started_from {
        parent.procedure_mut().expect("procedure step fenced").started_from.clone_from(marks);
    }
    parent.attempt = step;
    parent.phase = Phase::Active(Active::Idle);
    crate::inbox::take(&mut parent, read, None, None);
    let mut delegates = List::with_capacity(env.limits.delegates);
    for child in &parent.delegates {
        delegates.push(*child).expect("bounded delegates");
    }
    for (at, member) in decision.batch.iter().enumerate() {
        delegates.push(member.number).expect("batch checked");
        staged
            .batch_members
            .push((member.number, crate::bound_executor(member.executor, bindings, at)))
            .expect("admitted batch bound");
        staged.batch_goals = staged.batch_goals.checked_add(u32::from(member.tracked.is_some())).expect("batch bound");
        let mut numbers = match staged.funding_numbers(member.funder) {
            Some(numbers) => numbers,
            None => staged.numbers(domain, member.funder).expect("batch funder checked"),
        };
        numbers.reserved = numbers.reserved.checked_add(member.numbers.budget).expect("batch checked");
        staged.funding.push((member.funder, numbers)).expect("batch bound");
    }
    parent.delegates = delegates.into_boxed();
    staged.rows.push(parent).expect("one procedure projection");
    for release in &released {
        staged.release_notice(domain, &env.limits, release);
    }
    check_parts(domain, &mut staged, env, number, decision, reads_project)?;
    Ok(Checked { plans: staged.plans.into_boxed(), released, started_from })
}

fn started_from(
    task: &crate::TaskRecord,
    limits: &Limits,
    marks: &[u64],
) -> Result<Option<Box<[u64]>>, crate::Problem> {
    if marks.is_empty() {
        return Ok(None);
    }
    let mut started = List::with_capacity(limits.dependencies);
    for dependency in task.started_from() {
        started.push(*dependency).expect("marks bounded by dependencies");
    }
    for dependency in marks {
        if !task.dependencies.contains(dependency) {
            return Err(crate::Problem::naming(Some(task.number), Refusal::Dependencies, &[*dependency]));
        }
        if !started.as_slice().contains(dependency) {
            started.push(*dependency).expect("marks are a subset of dependencies");
        }
    }
    Ok(Some(started.into_boxed()))
}

fn check_parts(
    domain: &Domain,
    staged: &mut crate::compound::Staged,
    env: &Env<Limits>,
    number: u64,
    decision: &ProcedureDecision,
    reads_project: bool,
) -> Result<(), crate::Problem> {
    let project = record(domain, number).expect("step task checked").project;
    for part in &decision.amendments {
        let plan = match crate::control::check_amend(
            domain,
            staged,
            env,
            Party::Task(number),
            part.clone(),
            &[],
            reads_project,
        ) {
            Ok(plan) => crate::compound::Plan::Amend(Box::new(plan)),
            Err(problem) => return Err(*problem),
        };
        retain(domain, staged, env, plan)?;
    }
    for part in &decision.messages {
        if part.message.word.from != Party::Task(number) {
            return Err(problem(part.message.task, Refusal::Reference));
        }
        let message = part.message.clone();
        let checked = match part.notice {
            Some(question) => crate::inbox::check_notice(
                domain,
                staged,
                env,
                project,
                message,
                crate::NoticeCredit { asker: number, question },
            ),
            None => crate::inbox::check_message(domain, staged, env, project, message, false),
        };
        let plan = match checked {
            Ok(mut plan) => {
                if part.notice.is_none() && part.message.word.kind == crate::MessageKind::Question {
                    plan.answering_person = part.answering_person;
                    plan.relays = part.relays;
                }
                crate::compound::Plan::Message(Box::new(plan))
            }
            Err(problem) => return Err(*problem),
        };
        retain(domain, staged, env, plan)?;
    }
    for proposal in &decision.proposals {
        if proposal.proposer != number {
            return Err(problem(number, Refusal::Reference));
        }
        if let Some(problem) = crate::proposals::admission_problem_staged(domain, staged, &env.limits, proposal) {
            return Err(problem);
        }
        retain(domain, staged, env, crate::compound::Plan::Proposal(Box::new(proposal.clone())))?;
    }
    for part in &decision.cancels {
        if record(domain, part.task).is_none() {
            return Err(problem(part.task, Refusal::Unknown));
        }
        if !crate::control::allowed(domain, part.task, Party::Task(number), env.limits.tasks) {
            return Err(problem(part.task, Refusal::Reference));
        }
        if staged.closing.as_slice().contains(&part.task) {
            return Err(problem(part.task, Refusal::State));
        }
        let plan = match crate::control::check_cancel(domain, staged, env, Party::Task(number), part.clone()) {
            Ok(plan) => crate::compound::Plan::Cancel(Box::new(plan)),
            Err(problem) => return Err(*problem),
        };
        retain(domain, staged, env, plan)?;
    }
    Ok(())
}

fn retain(
    domain: &Domain,
    staged: &mut crate::compound::Staged,
    env: &Env<Limits>,
    plan: crate::compound::Plan,
) -> Result<(), crate::Problem> {
    if let Err(problem) = staged.check_placed_change(&plan) {
        return Err(*problem);
    }
    staged.after(domain, &env.limits, &plan);
    assert!(staged.plans.push(plan).is_ok(), "bounded procedure parts");
    Ok(())
}

fn check_words(task: &crate::TaskRecord, limits: &Limits, words: Option<&[u8]>) -> Result<(), crate::Problem> {
    let Some(words) = words else { return Ok(()) };
    let mut spec = task.spec.clone();
    spec.words = Box::from(words);
    if !crate::batch::valid_spec(limits, &spec) {
        return Err(problem(task.number, Refusal::Spec));
    }
    Ok(())
}

fn end_step(domain: &mut Domain, env: &Env<Limits>, number: u64, end: StepEnd, out: &mut Queue<Request>) {
    match end {
        StepEnd::Result(result) => {
            let executor = record(domain, number).expect("procedure task live").executor();
            let ending = crate::failed::ending(result, executor, &env.limits);
            task_mut(domain, number).expect("procedure task live").record.phase =
                Phase::Closing(Closing { stage: Stage::Delegates, ending });
            publish(domain, env, number, out);
        }
        StepEnd::Hold(why) => crate::run::hold(domain, env, number, why, out),
        StepEnd::HoldFrom { why, source } => crate::run::hold_from(domain, env, number, why, Some(source), out),
        StepEnd::Wait => publish(domain, env, number, out),
    }
}

fn check_shape(limits: &Limits, number: u64, decision: &ProcedureDecision) -> Result<(), crate::Problem> {
    let (mut ordinary, mut notices) = (0_u32, 0_u32);
    for part in &decision.messages {
        if part.notice.is_some() {
            notices = notices.saturating_add(1);
        } else {
            ordinary = ordinary.saturating_add(1);
        }
    }
    if decision.cancels.len() > skein_lib::length::usize_of(limits.batch)
        || decision.amendments.len() > skein_lib::length::usize_of(limits.batch)
        || ordinary > limits.batch
        || notices > limits.inbox_messages
        || decision.proposals.len() > 1
    {
        return Err(problem(number, Refusal::Batch));
    }
    if let StepEnd::HoldFrom { why, source } = &decision.end
        && (!crate::boundary::valid_hold(*why)
            || crate::placed::is_placed(*why)
            || !crate::hold_origin::valid(limits, *why, Some(source)))
    {
        return Err(problem(number, Refusal::Holds));
    }
    Ok(())
}
