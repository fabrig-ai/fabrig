//! Task-child decisions routed to people, hosts and connectors
//! (`domain/engine/vocabulary.md`, section 1.4).

mod done;
mod escalations;
mod lifecycle;
mod made;
mod notices;
mod proposals;
pub(super) mod refused;
mod save;
pub(crate) mod terminals;

use crate::{
    Core, Limits, Output,
    routing::{
        Work,
        flight::{Flight, Internal, Kind},
    },
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn tag_task_outputs(core: &mut Core, env: &Env<Limits>, child: Queue<tasks::Request>) -> Queue<Output> {
    tag_outputs(core, env, child, &mut None)
}

pub(super) const TURN_ADMISSION: skein_lib::Token = skein_lib::Token::new(0);

struct TurnAdmission {
    record: crate::TurnRecord,
    accepted: Option<Result<tasks::Accepted, ()>>,
}

fn tag_outputs(
    core: &mut Core,
    env: &Env<Limits>,
    mut child: Queue<tasks::Request>,
    turn: &mut Option<TurnAdmission>,
) -> Queue<Output> {
    let mut pending = Queue::uncapped();
    for _ in 0..child.len() {
        pending.push(child.pop().expect("task output count"));
    }
    let mut out = Queue::uncapped();
    for _ in 0..env.limits.routes {
        let Some(next) = pending.pop() else { break };
        tag_tasks(core, env, next, &mut pending, &mut out, turn);
    }
    let holders = core.tasks.live_agent_tasks();
    if core.watches.settings_holders_changed(holders) {
        core.touch_settings();
    }
    let capacity_mark = core.tasks.capacity_mark();
    if core.watches.task_capacity_changed(capacity_mark) {
        core.touch_deployment();
    }
    assert!(pending.is_empty(), "task_routes_drained");
    out
}

/// Only the application card route owns this synchronous child result.
pub(super) fn make_card(
    core: &mut Core,
    env: &Env<Limits>,
    act: tasks::MakingCard,
) -> (Queue<Output>, Result<u64, tasks::CardRefusal>) {
    let subscription = if act.bound.is_some() { act.subscription } else { None };
    let mut child = Queue::uncapped();
    super::step::step_tasks(core, env, tasks::Event::MakeCard(act), &mut child);
    let mut pending = Queue::uncapped();
    let mut result = None;
    for _ in 0..child.len() {
        let next = child.pop().expect("task output count");
        if let tasks::Request::Card(answer) = next {
            result = Some(answer);
        } else {
            pending.push(next);
        }
    }
    let result = result.expect("card admission answers synchronously");
    if let Ok(task) = result {
        assert!(crate::fresh(&mut core.counters, crate::Family::Task) == Some(task), "card number preflighted");
        if let Some(subscription) = subscription {
            assert!(
                crate::fresh(&mut core.counters, crate::Family::Message) == Some(subscription),
                "card watch number preflighted"
            );
        }
    }
    (tag_outputs(core, env, pending, &mut None), result)
}

/// Only this decision holds the transcript; the tasks child sees its accounting, not its body.
pub(crate) fn admit_turn(
    core: &mut Core,
    env: &Env<Limits>,
    event: tasks::Event,
    record: crate::TurnRecord,
) -> (Queue<Output>, bool) {
    let mut child = Queue::uncapped();
    super::step::step_tasks(core, env, event, &mut child);
    let mut turn = Some(TurnAdmission { record, accepted: None });
    let mut out = tag_outputs(core, env, child, &mut turn);
    let TurnAdmission { record, accepted } = turn.expect("local turn admission");
    let Ok(accepted) = accepted.expect("turn admission answers synchronously") else { return (out, false) };
    let mut kept = super::run::turns::route_accepted_turn(core, env, accepted, record);
    for _ in 0..kept.len() {
        out.push(kept.pop().expect("accepted turn output count"));
    }
    (out, true)
}

struct BindingRefusal {
    to: ReplyTo,
    problem: tasks::Problem,
}

#[expect(clippy::result_large_err, reason = "preserve the exact binding refusal for each task route")]
fn bind_creation(
    core: &Core,
    limits: &Limits,
    event: &mut tasks::Event,
    checked: Option<&[tasks::Executor]>,
) -> Result<Box<[Option<tasks::CharterBinding>]>, BindingRefusal> {
    let (to, creator, origin, batch) = if let tasks::Event::Make { reply_to, creator, maker, batch, .. } = event {
        (reply_to, *creator, tasks::MakeOrigin::Ordinary(*maker).recipe_origin(), batch)
    } else if let tasks::Event::MakeApplicationDelegate { reply_to, task, batch, .. } = event {
        (reply_to, tasks::Party::Task(*task), tasks::MakeOrigin::ApplicationDelegate.recipe_origin(), batch)
    } else if let tasks::Event::MakeResultFollowups { reply_to, proposer, batch, .. } = event {
        (reply_to, tasks::Party::Task(*proposer), tasks::RecipeOrigin::Delegate, batch)
    } else if let tasks::Event::Activation {
        reply_to,
        task,
        end: tasks::End::FinishedWithFollowups { followups: tasks::ResultFollowups::Delegates(batch), .. },
        ..
    } = event
    {
        if let Some(row) = core.tasks.task(*task)
            && row.flags.result_conversation()
        {
            match row.phase {
                tasks::Phase::Active(_) | tasks::Phase::Held { was: tasks::Was::Active(_), .. } => {
                    // The tasks child takes the finish as a park, not a new batch.
                    return Ok(Box::new([]));
                }
                tasks::Phase::Waiting
                | tasks::Phase::Closing(_)
                | tasks::Phase::Ended(_)
                | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Closing(_), .. } => {}
            }
        }
        (reply_to, tasks::Party::Task(*task), tasks::RecipeOrigin::Delegate, batch)
    } else {
        return Ok(Box::new([]));
    };
    let bound = match core.bind_batch(limits, crate::settings::binding::creator_task(creator), batch, checked) {
        Ok(bindings) => match core.tasks.check_recipes(&limits.tasks, creator, origin, batch, None) {
            Ok(()) => Ok(bindings),
            Err(problem) => Err(problem),
        },
        Err(problem) => Err(problem),
    };
    match bound {
        Ok(bindings) => Ok(bindings),
        Err(problem) => Err(BindingRefusal { to: super::flight::take_reply(to), problem }),
    }
}

fn not_offered(core: &mut Core, env: &Env<Limits>, refusal: BindingRefusal) -> Queue<Output> {
    let BindingRefusal { to, problem } = refusal;
    let token = to.into_token();
    let id = skein_lib::Id::from_token(token);
    let mut out = Queue::uncapped();
    if problem.why == tasks::Refusal::Executor
        && let Some(
            Flight::Made { request, .. }
            | Flight::Goal { request, .. }
            | Flight::PersonProposal(crate::PersonProposalRoute::Accepting { request, .. }),
        ) = core.flights.get(id)
    {
        let request = *request;
        core.tasks.unpin_reports(token);
        core.flights.reclaim(id);
        super::children::append_people(
            core,
            env,
            jig_domain_people::Event::Decided {
                request,
                outcome: jig_domain_people::Outcome::refused(jig_domain_people::Refusal::NotOffered),
            },
            &mut out,
        );
        return out;
    }
    let mut child = Queue::uncapped();
    child.push(tasks::Request::Refused { reply_to: ReplyTo::new(token), problem });
    tag_task_outputs(core, env, child)
}

fn route_proposal(core: &mut Core, env: &Env<Limits>, mut event: tasks::Event) -> Queue<Output> {
    let bindings = match bind_creation(core, &env.limits, &mut event, None) {
        Ok(bindings) => bindings,
        Err(refusal) => return not_offered(core, env, refusal),
    };
    let mut out = Queue::uncapped();
    if let tasks::Event::Make { batch, reply_to, .. }
    | tasks::Event::MakeApplicationDelegate { batch, reply_to, .. }
    | tasks::Event::MakeResultFollowups { batch, reply_to, .. } = &mut event
        && let Err(problem) = core.batch_accounts(batch)
    {
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem });
        return tag_task_outputs(core, env, out);
    }
    if let tasks::Event::Amend { operation: tasks::Amend { task, amendment, funder, .. }, reply_to, .. }
    | tasks::Event::AmendStanding { operation: tasks::Amend { task, amendment, funder, .. }, reply_to, .. } =
        &mut event
        && let Err(why) = core.admit_amendment(*task, amendment, *funder)
    {
        let problem = tasks::Problem::new(Some(*task), why);
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem });
        return tag_task_outputs(core, env, out);
    }
    super::step::step_tasks_with_charters(core, env, event, &bindings, &mut out);
    tag_task_outputs(core, env, out)
}

pub(crate) fn route_connector_repair(
    core: &mut Core,
    work: &mut Queue<Work>,
    repair: jig_domain_contract::procedures::Repair,
) -> Queue<Output> {
    let jig_domain_contract::procedures::Repair { seed, executor, spec, contract, holdings } = repair;
    if seed.budget == 0 {
        match executor {
            tasks::Executor::Procedure { .. } => {}
            tasks::Executor::Agent { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => {
                return Queue::uncapped();
            }
        }
    }
    let (period, pool) = seed.opens;
    if let Some(open) = period {
        let event = crate::funding::pools::open_period(open);
        work.push(Work::Tasks(event));
    }
    if let Some(open) = pool {
        let event = crate::funding::pools::carve_pool(open);
        work.push(Work::Tasks(event));
    }
    work.push(Work::Tasks(tasks::Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: ReplyTo::new(core.flights.internal(Internal::Repair { number: seed.number })),
        creator: tasks::Party::Deployment { project: seed.project },
        batch: Box::new([tasks::New {
            wake_mark: false,
            recipe: None,
            recipes: None,
            symbols: Box::new([]),
            charter: None,
            cadence: None,
            charter_scope: tasks::CharterScope::Project,
            deadline: jig_domain_tasks::Deadline::Named,
            label: 0,
            flags: jig_domain_tasks::Flags::PLAIN,
            number: seed.number,
            project: seed.project,
            executor,
            llm: None,
            spec,
            contract,
            numbers: tasks::Numbers { budget: seed.budget, spent: 0, spent_below: 0, reserved: 0 },
            authority: seed.authority,
            funder: seed.funder,
            dependencies: Box::new([]),
            holdings,
            wake: tasks::WakePolicy::DEFAULT,
            recurring: None,
            tracked: None,
        }]),
    }));
    Queue::uncapped()
}

/// The pool opens precede the task in one decision (jig/docs/design/domain/authority.md, 6.1).
pub(crate) fn route_person_task(
    core: &mut Core,
    work: &mut Queue<Work>,
    seed: Box<crate::PersonSeed>,
    executor: tasks::Executor,
    llm: Option<tasks::LlmChoice>,
    spec: tasks::Spec,
    contract: tasks::Contract,
) -> Queue<Output> {
    let (period, pool) = seed.opens;
    if let Some(open) = period {
        let event = crate::funding::pools::open_period(open);
        work.push(Work::Tasks(event));
    }
    if let Some(open) = pool {
        let event = crate::funding::pools::carve_pool(open);
        work.push(Work::Tasks(event));
    }
    work.push(Work::Tasks(tasks::Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: ReplyTo::new(core.flights.internal(Internal::Repair { number: seed.number })),
        creator: tasks::Party::Deployment { project: jig_domain_people::DEPLOYMENT },
        batch: Box::new([tasks::New {
            wake_mark: false,
            recipe: None,
            recipes: None,
            symbols: Box::new([]),
            charter: None,
            cadence: None,
            charter_scope: tasks::CharterScope::Project,
            deadline: tasks::Deadline::Named,
            label: 0,
            flags: tasks::Flags::PLAIN,
            number: seed.number,
            project: jig_domain_people::DEPLOYMENT,
            executor,
            llm,
            spec,
            contract,
            numbers: tasks::Numbers { budget: seed.authority.budget.spend, spent: 0, spent_below: 0, reserved: 0 },
            authority: seed.authority,
            funder: seed.funder,
            dependencies: Box::new([]),
            holdings: Box::new([]),
            wake: tasks::WakePolicy::DEFAULT,
            recurring: None,
            tracked: None,
        }]),
    }));
    Queue::uncapped()
}

pub(crate) fn route_tasks(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut event: tasks::Event,
) -> Queue<Output> {
    if let tasks::Event::Claim { task, attempt, reply_to, .. } = &mut event {
        let request = super::flight::take_reply(reply_to).into_token();
        if !super::run::claim::fits(core, request, *task, *attempt) {
            return super::run::claim::no_room(core, work, request, *task);
        }
        *reply_to = ReplyTo::new(request);
    }
    route_batch(core, env, work, event, None)
}

pub(crate) fn resume_resources(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    batch: crate::effects::resources::Batch,
) -> Queue<Output> {
    let event = batch.kind.event(batch.reply_to, batch.members);
    route_batch(core, env, work, event, Some((batch.deadline, &batch.checked)))
}

fn route_batch(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut event: tasks::Event,
    resumed: Option<(skein_lib::Time, &[tasks::Executor])>,
) -> Queue<Output> {
    if let Some(token) = super::flight::request_token(&mut event)
        && let Some(Flight::PersonProposal(_)) = core.flights.get(skein_lib::Id::from_token(token))
    {
        return route_proposal(core, env, event);
    }
    let mut event = if let tasks::Event::Procedure { reply_to, task, step, read, decision, .. } = event {
        return super::effect::procedure::apply(core, env, reply_to, task, step, read, decision);
    } else {
        event
    };
    let token = super::flight::request_token(&mut event);
    let checked = match resumed {
        Some((_, checked)) => Some(checked),
        None => match token {
            Some(token) => match core.flights.get(skein_lib::Id::from_token(token)) {
                Some(Flight::Made { route, .. }) => Some(route.executors.as_ref()),
                Some(Flight::Delegating { route: (_, _, _, checked), .. }) => Some(checked.as_ref()),
                _ => None,
            },
            None => None,
        },
    };
    let bindings = match bind_creation(core, &env.limits, &mut event, checked) {
        Ok(bindings) => bindings,
        Err(refusal) => return not_offered(core, env, refusal),
    };
    let deadline = match resumed {
        Some((deadline, _)) => Some(deadline),
        None => None,
    };
    let mut out = Queue::uncapped();
    if let tasks::Event::Amend { operation: tasks::Amend { task, amendment, funder, .. }, reply_to, .. }
    | tasks::Event::AmendStanding { operation: tasks::Amend { task, amendment, funder, .. }, reply_to, .. } =
        &mut event
        && let Err(why) = core.admit_amendment(*task, amendment, *funder)
    {
        let problem = tasks::Problem::new(Some(*task), why);
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem });
        return tag_task_outputs(core, env, out);
    }
    if let tasks::Event::Amend { operation: tasks::Amend { task, amendment, .. }, reply_to, .. }
    | tasks::Event::AmendStanding { operation: tasks::Amend { task, amendment, .. }, reply_to, .. } = &mut event
        && let Some(tasks::Tracking::Tracked { .. }) = amendment.tracked
        && let Some(row) = core.tasks.task(*task)
        && row.tracked.is_none()
        && core.effects.projections().len() >= env.limits.tasks.tasks
    {
        let problem = tasks::Problem::new(Some(*task), tasks::Refusal::Goals);
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem });
        return tag_task_outputs(core, env, out);
    }
    let make = if let tasks::Event::Make { reply_to, creator, batch, .. } = &mut event {
        Some((reply_to, *creator, batch))
    } else if let tasks::Event::MakeApplicationDelegate { reply_to, task, batch, .. } = &mut event {
        Some((reply_to, tasks::Party::Task(*task), batch))
    } else {
        None
    };
    if let Some((reply_to, creator, batch)) = make
        && let Err(problem) = core.make_room(&env.limits, creator, batch)
    {
        if let Some(capacity) = problem.capacity {
            core.tasks.remember_capacity(env.wall, capacity);
        }
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem });
        return tag_task_outputs(core, env, out);
    }
    if let tasks::Event::MakeApplicationDelegate { task, batch, reply_to, .. } = &mut event
        && let Err(why) = core.check_application_person(*task, batch)
    {
        let reply_to = super::flight::take_reply(reply_to);
        out.push(tasks::Request::Refused { reply_to, problem: tasks::Problem::new(Some(*task), why) });
        return tag_task_outputs(core, env, out);
    }
    let Some(event) = defer_creation(core, env, event, &bindings, &mut out, deadline) else {
        return tag_task_outputs(core, env, out);
    };
    let event = match super::party::batch_reads::admit(core, env, work, event) {
        Ok(event) => event,
        Err(requests) => return requests,
    };
    let event = match question_event(core, env, event) {
        Ok(event) => event,
        Err(refused) => {
            out.push(refused);
            return tag_task_outputs(core, env, out);
        }
    };
    apply_task_event(core, env, work, event, &bindings, out)
}

fn apply_task_event(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: tasks::Event,
    bindings: &[Option<tasks::CharterBinding>],
    mut out: Queue<tasks::Request>,
) -> Queue<Output> {
    let freeze = if let tasks::Event::AmendStanding { operation, binding: Some(_), .. } = &event {
        core.inferred_run_charter(operation.task)
    } else {
        None
    };
    super::step::step_tasks_with_charters(core, env, event, bindings, &mut out);
    let mut frozen = Queue::uncapped();
    if let Some((task, charter)) = freeze {
        core.freeze_rebound_claim_charter(task, charter, &mut frozen);
    }
    crate::effects::resources::resume(core, work);
    let mut tagged = tag_task_outputs(core, env, out);
    while let Some(next) = tagged.pop() {
        frozen.push(next);
    }
    frozen
}
fn defer_creation(
    core: &mut Core,
    env: &Env<Limits>,
    event: tasks::Event,
    bindings: &[Option<tasks::CharterBinding>],
    out: &mut Queue<tasks::Request>,
    deadline: Option<skein_lib::Time>,
) -> Option<tasks::Event> {
    use crate::effects::resources::Kind;
    let (reply_to, kind, batch) = if let tasks::Event::Make { reply_to, creator, maker, batch, places, .. } = event {
        (reply_to, Kind::Creation { creator, maker, places }, batch)
    } else if let tasks::Event::MakeApplicationDelegate { reply_to, task, batch, .. } = event {
        (reply_to, Kind::ApplicationDelegate { task }, batch)
    } else if let tasks::Event::MakeResultFollowups { reply_to, proposer, proposal, batch, .. } = event {
        (reply_to, Kind::Result { proposer, proposal }, batch)
    } else {
        return Some(event);
    };
    if let Err(problem) = core.admit_batch(&env.limits, kind.by(), &batch, bindings) {
        out.push(tasks::Request::Refused { reply_to, problem });
        return None;
    }
    crate::effects::resources::defer(core, env, reply_to, kind, (batch, bindings), out, deadline)
}

// Route before admission. A question reaching a conversation keeps its pass
// mark, but the direct-answer policy lets the requesting person answer it.
#[expect(clippy::result_large_err, reason = "a refused entrance reports the addressed task")]
fn question_event(core: &Core, env: &Env<Limits>, event: tasks::Event) -> Result<tasks::Event, tasks::Request> {
    let tasks::Event::Message { reply_to, project, mut operation } = event else { return Ok(event) };
    if let Err(why) = crate::admission::messages::route(core, env.limits.tasks.depth, project, &mut operation) {
        return Err(tasks::Request::Refused { reply_to, problem: tasks::Problem::new(Some(operation.task), why) });
    }
    if let Some(person) = conversation_question(core, &operation) {
        return Ok(tasks::Event::PersonQuestion {
            reply_to,
            project,
            task: operation.task,
            person,
            word: operation.word,
        });
    }
    Ok(tasks::Event::Message { reply_to, project, operation })
}

/// The conversation's person answers unless its charter answers for itself.
pub(crate) fn conversation_question(core: &Core, message: &tasks::Message) -> Option<u64> {
    if !core.config.person_answers() || message.word.kind != tasks::MessageKind::Question {
        return None;
    }
    let row = core.tasks.task(message.task)?;
    if core.answers_own(row) {
        return None;
    }
    core.conversation_requester(row)
}

pub(crate) fn result_words(result: tasks::TaskResult) -> Box<[u8]> {
    match result {
        tasks::TaskResult::Job { .. } => Box::new([]),
        tasks::TaskResult::NoChange { words, .. }
        | tasks::TaskResult::Report { words, .. }
        | tasks::TaskResult::Verdict { words, .. }
        | tasks::TaskResult::Change { words, .. } => words,
        tasks::TaskResult::Approved { words, .. } => match words {
            Some(words) => words,
            None => Box::new([]),
        },
        tasks::TaskResult::Failure { reason } => reason,
    }
}

pub(crate) fn ending_words(ending: tasks::Ending) -> Box<[u8]> {
    match ending {
        tasks::Ending::Done(result) => result_words(result),
        tasks::Ending::Failed { reason } => reason,
        tasks::Ending::Cancelled { reason, result, .. } => match result {
            Some(result) => result_words(result),
            None => reason,
        },
    }
}

pub(crate) fn result_notice(ending: tasks::Ending) -> (tasks::ResultKind, Box<[u8]>) {
    match ending {
        tasks::Ending::Done(result) => match result {
            tasks::TaskResult::Job { bytes } => (tasks::ResultKind::Job, bytes),
            tasks::TaskResult::Approved { state, words } => {
                let words_present = words.is_some();
                let words = match words {
                    Some(words) => words,
                    None => Box::new([]),
                };
                (tasks::ResultKind::Approved { state, words_present }, words)
            }
            tasks::TaskResult::NoChange { words, raised } => (tasks::ResultKind::NoChange { raised }, words),
            tasks::TaskResult::Report { words, raised } => (tasks::ResultKind::Report { raised }, words),
            tasks::TaskResult::Verdict { code, words, fields, raised } => {
                (tasks::ResultKind::Verdict { code, fields, raised }, words)
            }
            tasks::TaskResult::Change { connector, kind, resource, words, raised, .. } => {
                (tasks::ResultKind::Change { connector, kind, resource, raised }, words)
            }
            tasks::TaskResult::Failure { reason } => (tasks::ResultKind::Failed, reason),
        },
        tasks::Ending::Failed { reason } => (tasks::ResultKind::Failed, reason),
        tasks::Ending::Cancelled { reason, .. } => (tasks::ResultKind::Cancelled, reason),
    }
}

fn follow(core: &mut Core, env: &Env<Limits>, event: tasks::Event, pending: &mut Queue<tasks::Request>) {
    let (event, procedure) = if let tasks::Event::Procedure { reply_to, task, step, read, decision, .. } = event {
        let token = reply_to.into_token();
        (
            tasks::Event::Procedure { reads_project: false, reply_to: ReplyTo::new(token), task, step, read, decision },
            Some(token),
        )
    } else {
        (event, None)
    };
    let mut child = Queue::uncapped();
    super::step::step_tasks(core, env, event, &mut child);
    for _ in 0..child.len() {
        let request = child.pop().expect("continuation output count");
        if let tasks::Request::ProcedureRefused { .. } = &request
            && let Some(token) = procedure
        {
            drop(core.flights.land_kind(token, Kind::ProcedureStep));
        }
        pending.push(request);
    }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive dispatch routes each task-child answer")]
fn tag_tasks(
    core: &mut Core,
    env: &Env<Limits>,
    next: tasks::Request,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
    turn: &mut Option<TurnAdmission>,
) {
    match next {
        tasks::Request::ProcedureNotice { connector, ask } => out.push(Output::Port(crate::engine::Request::Ask(
            jig_domain_contract::Connector(connector),
            jig_domain_contract::Ask::Procedures(ask),
        ))),
        tasks::Request::Card(_) => unreachable!("the card route takes its own result"),
        tasks::Request::ProcedureQuestions { .. } => unreachable!("the procedure step route takes its credits"),
        tasks::Request::ProcedureRefused { task, step, problem } => {
            refused::procedure_refused(core, task, step, problem, out);
        }
        tasks::Request::Lifted { reply_to, released } => terminals::lifted(core, env, reply_to, released, out),
        tasks::Request::MovedToNewest { .. } => unreachable!("settings move consumes its counts"),
        tasks::Request::WordsRecorded { reply_to, task, recorded, unknown } => {
            let id = skein_lib::Id::from_token(reply_to.into_token());
            let (request, key, part) = match core.flights.get(id) {
                Some(Flight::Call { request, route: crate::RoutedCall::MarkRead(key), .. }) => {
                    (*request, *key, crate::CallPart::WordsRecorded { recorded, unknown })
                }
                Some(Flight::Call {
                    request,
                    route: crate::RoutedCall::RecordNote { key, name, revision, change },
                    ..
                }) => (
                    *request,
                    *key,
                    crate::CallPart::NoteWritten {
                        name: *name,
                        revision: *revision,
                        lines: change.lines,
                        added: change.added,
                        removed: change.removed,
                        first: change.first,
                        recorded,
                        unknown,
                    },
                ),
                Some(_) | None => return,
            };
            assert!(task == key.task, "a run records only its task's words");
            core.flights.reclaim(id);
            super::run::calls::call_decision(core, out, ReplyTo::new(request), key, part);
        }
        tasks::Request::Released { revision } => terminals::released(core, env, revision, out),
        tasks::Request::ReleasedProjectCharters { project, revision } => {
            core.release_project_charters(project, revision, out);
        }
        tasks::Request::Erase { key } => terminals::erase(key, out),
        tasks::Request::Relay { task, .. } => terminals::relay(core, env, task, out),
        tasks::Request::PersonProposed { reply_to, proposal } => {
            proposals::person_proposed(core, env, reply_to, proposal, pending, out);
        }
        tasks::Request::PersonProposalDecided { reply_to, proposer, number, outcome } => {
            proposals::person_proposal_decided(core, env, reply_to, proposer, number, outcome, out);
        }
        tasks::Request::EscalationDecided { reply_to, task, revision, outcome } => {
            escalations::escalation_decided(core, env, reply_to, task, revision, outcome, out);
        }
        tasks::Request::ResolveUncertain { task: _, entry, again } => {
            terminals::resolve_uncertain(core, entry, again, out);
        }
        tasks::Request::Deferred { reply_to, message, subject } => {
            terminals::deferred(core, reply_to, message, subject, out);
        }
        tasks::Request::Sent { reply_to, task, word, .. } => terminals::sent(core, env, reply_to, task, word, out),
        tasks::Request::RecurringDue { task, period, members } => {
            lifecycle::recurring_due(core, env, task, period, members, pending);
        }
        tasks::Request::Adopt { task, attempt, kept } => lifecycle::adopt(core, env, task, attempt, kept),
        tasks::Request::Stop { task, attempt } => terminals::stop(task, attempt, out),
        tasks::Request::RestoreRefused { .. } => terminals::restore_refused(core),
        tasks::Request::Waiting { .. }
        | tasks::Request::EscalationsInspected { .. }
        | tasks::Request::EscalationsRechecked { .. } => {}
        tasks::Request::Taken { task, holdings } => terminals::taken(core, env, task, holdings, pending, out),
        tasks::Request::ResourceNotice { connector, ask } => terminals::resource_notice(out, connector, ask),
        tasks::Request::HoldReleased { task, resource } => terminals::resource_notice(
            out,
            resource.connector,
            jig_domain_contract::resources::Ask::HoldReleased { task, resource },
        ),
        tasks::Request::WriterTaken { task, resource, writer } => terminals::resource_notice(
            out,
            resource.connector,
            jig_domain_contract::resources::Ask::WriterTaken { task: Some(task), resource, writer },
        ),
        tasks::Request::WriterFreed { task, resource, writer } => terminals::resource_notice(
            out,
            resource.connector,
            jig_domain_contract::resources::Ask::WriterFreed { task, resource, writer },
        ),
        tasks::Request::EndTopic { task, subscription, connector } => {
            terminals::end_topic(task, subscription, connector, out);
        }
        tasks::Request::WriterWaiting { reply_to, .. } => {
            if let Some(Flight::Claim(claim)) = core.flights.land_kind(reply_to.into_token(), Kind::Claim) {
                terminals::claim_failed(core, env, claim.task, None, pending, out);
            }
        }
        tasks::Request::EscalationNeeded { context } => {
            escalations::escalation_needed(core, env, context, pending, out);
        }
        tasks::Request::EscalationStalled { task, revision, holder } => {
            escalations::escalation_stalled(core, env, task, revision, holder, pending, out);
        }
        tasks::Request::ProposalStalled { proposer, proposal, holder } => {
            proposals::proposal_stalled(core, env, proposer, proposal, holder, pending);
        }
        tasks::Request::ProposalRerouteNeeded { proposer, proposal } => {
            proposals::proposal_reroute_needed(core, env, proposer, proposal, pending);
        }
        tasks::Request::Made { reply_to, tasks } => made::made(core, env, reply_to, tasks, pending, out),
        tasks::Request::ProposalDecided { reply_to, proposer, number, outcome } => {
            proposals::proposal_decided(core, env, reply_to, proposer, number, outcome, out);
        }
        tasks::Request::CompoundRefused { reply_to, at, problem } => {
            refused::compound_refused(core, env, reply_to, at, problem, out);
        }
        tasks::Request::Done { reply_to } => done::done(core, env, reply_to, pending, out),
        tasks::Request::Save { record } => save::save(core, env, record, pending, out),
        tasks::Request::Acknowledged { reply_to, task, attempt, parked, .. } => {
            terminals::acknowledged(core, reply_to, task, attempt, parked, out);
        }
        tasks::Request::TurnAcknowledged { reply_to, task, attempt, turn: number, accepted } => {
            let request = reply_to.into_token();
            if let Some(turn) = turn {
                assert!(request == TURN_ADMISSION, "turn admission's terminal");
                let record = &turn.record;
                assert!((task, attempt, number) == (record.task, record.attempt, record.turn), "admitted turn");
                assert!(turn.accepted.is_none(), "one turn admission terminal");
                turn.accepted = Some(Ok(accepted));
            }
        }
        tasks::Request::Ended { task, requester, ending, wake, forced } => {
            lifecycle::ended(core, env, task, (requester, wake, forced), ending, pending, out);
        }
        tasks::Request::Refused { reply_to, problem } => {
            if let Some(turn) = turn
                && reply_to == ReplyTo::new(TURN_ADMISSION)
            {
                let _refused = reply_to.into_token();
                assert!(problem.task == Some(turn.record.task), "refused turn's task");
                assert!(turn.accepted.is_none(), "one turn admission terminal");
                turn.accepted = Some(Err(()));
            } else {
                refused::refused(core, env, reply_to, problem, pending, out);
            }
        }
        tasks::Request::PersonStallDue { task } => notices::person_stall_due(core, env, task, pending),
        tasks::Request::PersonStallRestored { task } => notices::person_stall_restored(core, env, task, pending),
        tasks::Request::QuestionOwedDue { task } => notices::question_owed_due(core, env, task, pending),
        tasks::Request::NothingAwaitedDue { task } => notices::nothing_awaited_due(core, env, task, pending),
        tasks::Request::RecheckStuck => super::step::step_tasks(core, env, tasks::Event::RecheckStuck, pending),
        tasks::Request::HoldingEntriesDue { task, entries } => {
            notices::holding_entries_due(core, env, task, entries, pending);
        }
        tasks::Request::HoldingNews { connector, holder, subject, generation, news } => {
            out.push(Output::Port(crate::engine::Request::Ask(
                contract::Connector(connector),
                contract::Ask::Topics(contract::topics::Ask::Holding { holder, subject, generation, news }),
            )));
        }
        tasks::Request::CloserDue { task } => lifecycle::closer_due(core, env, task, pending),
        tasks::Request::QuestionEndedDue { task, questions } => {
            notices::question_ended_due(core, env, task, questions, pending);
        }
        tasks::Request::MetDue { task, dependency, removed, by } => {
            notices::met_due(core, env, task, dependency, removed, by, pending);
        }
        tasks::Request::Notify { task, subscription, target, state, words } => {
            let child = notices::notify(core, env, task, subscription, target, state, words);
            append_generated(child, pending);
        }
        tasks::Request::Timer { task, subscription } => notices::timer(core, env, task, subscription, pending),
        tasks::Request::CadenceDue { task, turn } => notices::cadence(core, env, task, turn, pending),
        tasks::Request::Close { task, ending } => lifecycle::close(core, env, task, ending, pending, out),
        tasks::Request::Release { task, ending } => lifecycle::release(core, env, task, ending, pending, out),
        tasks::Request::Activate { context } => lifecycle::activate(core, context.task),
    }
}

fn append_generated(mut child: Queue<tasks::Request>, pending: &mut Queue<tasks::Request>) {
    for _ in 0..child.len() {
        let request = child.pop().expect("generated task output count");
        pending.push(request);
    }
}

pub(crate) mod erase;
