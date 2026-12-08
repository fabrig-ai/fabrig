//! Deployment acts retain the same child decisions as party requests (domain/people/acts.md, 3).
use super::dispatch::{Party, Routed};
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{Carried, Carrying, Core, Limits, Output, PersonTaskRoute, routing::Work};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_contract as contract;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    source: Option<u16>,
    act: Box<Act>,
    carrying: Option<Carrying>,
    models: Box<[Box<[u8]>]>,
) -> Queue<Output> {
    let carried = match &carrying {
        Some(Carrying::Key(value)) => Some(*value),
        Some(Carrying::Application { carried, .. }) => *carried,
        Some(Carrying::Settings(_) | Carrying::Proposed(_) | Carrying::Model(_)) | None => None,
    };
    let not_offered = people::Outcome::refused(people::Refusal::NotOffered);
    let (connector, reply) = match &act.by {
        Actor::Deployment { connector, reply, .. } => (connector, reply),
        Actor::Party { key, .. } => {
            let source = source.expect("port input; outside acts dispatch by actor");
            let mut out = Queue::uncapped();
            out.push(Output::Port(Request::Held(acted(
                None,
                people::ActKey { connector: source, key: *key },
                not_offered,
            ))));
            return crate::routing::application_routes::first(crate::routing::application_routes::number(carried), out);
        }
        Actor::Procedure { task, step } => {
            // A procedure must use its envelope, even from its own connector.
            let mut out = Queue::uncapped();
            if let Some(row) = core.tasks.task(*task)
                && let tasks::Executor::Procedure { connector, .. } = row.executor()
                && source == Some(connector)
            {
                out = crate::routing::effect::procedure::refused(
                    core,
                    *task,
                    *step,
                    contract::ops::Why::Refusal(people::Refusal::NotOffered),
                );
            }
            return crate::routing::application_routes::first(crate::routing::application_routes::number(carried), out);
        }
        Actor::Run { .. } => {
            // A connector cannot give the core a run act or answer to a host reply.
            return crate::routing::application_routes::first(
                crate::routing::application_routes::number(carried),
                Queue::uncapped(),
            );
        }
    };
    for op in &act.ops {
        if !jig_domain_authority::offered(&act.by, op) {
            return answer(act.by, source, carried, not_offered);
        }
    }
    if let Some(source) = source
        && (connector.0 != source || reply.is_some())
    {
        return answer(act.by, Some(source), carried, not_offered);
    }
    if !models.is_empty() {
        return answer(act.by, source, carried, not_offered);
    }
    if act.compound || act.ops.len() != 1 {
        return answer(
            act.by,
            source,
            carried,
            people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Operations }),
        );
    }
    let digest = match act.ops.as_slice() {
        [Op::AddKey { digest, .. }] => Some(*digest),
        _ => None,
    };
    let valid = match carrying {
        Some(Carrying::Key(value)) => digest == Some(value.digest),
        Some(Carrying::Settings(_) | Carrying::Proposed(_) | Carrying::Model(_) | Carrying::Application { .. }) => {
            false
        }
        None => digest.is_none(),
    };
    if !valid {
        return answer(act.by, source, carried, not_offered);
    }
    if core.stopping() {
        return answer(act.by, source, carried, people::Outcome::Again(people::Again::NotReady));
    }
    core.decision.hold_key_input(carried);
    let routed = super::people::route_people(core, env, work, people::Event::Act { act, models });
    let unused = crate::routing::application_routes::number(core.decision.take_key_input());
    crate::routing::application_routes::first(unused, routed)
}

fn answer(by: Actor, source: Option<u16>, carried: Option<Carried>, outcome: people::Outcome) -> Queue<Output> {
    let Actor::Deployment { connector, key, reply } = by else { unreachable!("deployment answer") };
    let held = match source {
        Some(source) => acted(None, people::ActKey { connector: source, key }, outcome),
        None => acted(reply, people::ActKey { connector: connector.0, key }, outcome),
    };
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Held(held)));
    crate::routing::application_routes::first(crate::routing::application_routes::number(carried), out)
}

pub(super) fn acted(reply_to: Option<ReplyTo>, key: people::ActKey, outcome: people::Outcome) -> Peer {
    match reply_to {
        Some(to) => Peer::Application(application::Out::Acted { to, outcome }),
        None => {
            Peer::Connector(contract::Connector(key.connector), contract::Released::Answered { key: key.key, outcome })
        }
    }
}

#[expect(clippy::too_many_lines, reason = "deployment dispatch lists every non-deployment operation explicitly")]
pub(crate) fn route(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    request: Token,
    people::DeploymentIntent { scope, op }: people::DeploymentIntent,
) {
    match op {
        Op::RemoveProject { grace } => {
            let project = scope.project();
            if let Err(why) = crate::admission::deletion::begin(core, env, work, out, request, project, grace) {
                refused(work, request, why);
            }
        }
        Op::MakeProject { maker, name, policy } => {
            let maker = maker.expect("admitted deployment project names its maker");
            super::projects::make_project_act(
                core,
                env,
                work,
                out,
                Party { request, person: maker, project: 0, role: None },
                name,
                policy,
            );
        }
        Op::MakeStanding { owner, member, charter, name } => {
            let mut routed = Routed::new(work);
            make_standing(core, env, &mut routed, request, scope.project(), owner, *member, charter, name);
            let mut placed = routed.finish(work);
            while let Some(next) = placed.pop() {
                out.push(next);
            }
        }
        Op::AmendStanding { task, amendment, charter } => {
            let mut routed = Routed::new(work);
            super::controls::amend_standing(
                core,
                env,
                &mut routed,
                request,
                scope.project(),
                task,
                *amendment,
                charter,
                super::amendment_reads::Evidence::new(&env.limits.tasks),
            );
            let mut placed = routed.finish(work);
            while let Some(next) = placed.pop() {
                out.push(next);
            }
        }
        Op::Close { task, grace, reason } => {
            let project = scope.project();
            if !core.open_project(project) {
                return refused(work, request, people::Refusal::Unknown);
            }
            if core.tasks.task(task).is_none() {
                return crate::routing::run::results::closed_subject(core, work, request, project, task);
            }
            if let Err(why) = close(core, env, work, request, project, task, grace, reason) {
                refused(work, request, why);
            }
        }
        Op::AddKey { provider, join, digest } => {
            account(core, work, out, request, people::AccountChange::AddKey { provider, join, digest });
        }
        Op::RemoveAccount { account: number } => {
            account(core, work, out, request, people::AccountChange::Remove { account: number });
        }
        Op::Adopt { adoption } => {
            let project = scope.project();
            if !core.open_project(project) {
                return refused(work, request, people::Refusal::Unknown);
            }
            out.push(Output::Port(Request::Ask(
                contract::Connector(adoption.resource.connector),
                contract::Ask::Lifecycle(contract::lifecycle::Ask::Adopt {
                    request,
                    application: core.application_part_request(request),
                    project,
                    permission_roles: core.connector_permission_roles(project, adoption.resource.connector),
                    adoption,
                }),
            )));
        }
        Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Amend { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::Rename { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Application { .. } => unreachable!("people routes only admitted deployment operations"),
    }
}
#[expect(clippy::too_many_arguments, reason = "standing creation carries the sent member and its explicit charter")]
fn make_standing(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    request: Token,
    project: u32,
    owner: u64,
    mut member: people::Member,
    charter: Option<contract::recipes::Name>,
    name: Option<Box<[u8]>>,
) {
    if !core.open_project(project) {
        return refused(&mut routed.work, request, people::Refusal::Unknown);
    }
    let role = core.people.role(owner, project);
    if role != Some(people::Role::Owner) {
        return refused(&mut routed.work, request, people::Refusal::Role { held: role });
    }
    if member.flags.ended_by != people::EndedBy::Standing {
        return refused(
            &mut routed.work,
            request,
            people::Refusal::NotWellFormed { at: 0, why: people::Malformed::EndedBy },
        );
    }
    if let Some(name) = charter {
        member.charter = Some(contract::recipes::CharterRef::Project(name));
    }
    super::create::create(
        core,
        env,
        routed,
        super::create::Creation {
            request,
            project,
            person: owner,
            role: people::Role::Owner,
            beneath: None,
            batch: Box::new([member]),
        },
        crate::routing::CreationBy::Standing { name },
    );
}

fn account(
    core: &mut Core,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    request: Token,
    change: people::AccountChange,
) {
    let holder = accounts::Holder::Deployment;
    let request = core.flights.fly(crate::routing::flight::Flight::Key { request, route: None });
    match super::key_routes::admitted(core, request, holder, None, change) {
        Ok(change) => work.push(Work::Account(accounts::Event::Change { request, holder, change })),
        Err(why) => {
            let outcome = people::Outcome::refused(why);
            let (request, unused) =
                super::key_routes::finished(core, request, &outcome).expect("admitted account continuation");
            if let Some(number) = unused {
                out.push(crate::routing::application_routes::unused(number));
            }
            work.push(Work::People(people::Event::Decided { request, outcome }));
        }
    }
}
fn refused(work: &mut Queue<Work>, request: Token, why: people::Refusal) {
    work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
}
#[expect(clippy::too_many_arguments, reason = "the close carries the original keyed request and its subject")]
fn close(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    project: u32,
    task: u64,
    grace: Option<skein_lib::Duration>,
    reason: Box<[u8]>,
) -> Result<(), people::Refusal> {
    let row = core.tasks.task(task).ok_or(people::Refusal::Unknown)?;
    if row.project != project {
        return Err(people::Refusal::Unknown);
    }
    match &row.phase {
        tasks::Phase::Ended(ending) => return Err(crate::routing::refusals::ended(ending)),
        tasks::Phase::Closing(closing) | tasks::Phase::Held { was: tasks::Was::Closing(closing), .. } => {
            return Err(crate::routing::refusals::ended(&closing.ending));
        }
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => {}
    }
    let standing = row.flags.ended_by == tasks::EndedBy::Standing;
    if !standing && !row.flags.conversation {
        return Err(people::Refusal::NotOffered);
    }
    let tasks::Party::Person(person) = row.requester else { return Err(people::Refusal::NotOffered) };
    if core.flights.person_task_flights() == core.config.person_task_capacity() {
        return Err(people::Refusal::Limit { which: people::LimitKind::LiveTasks });
    }
    let mut operations = List::with_capacity(
        u32::try_from(row.delegates.len()).expect("bounded delegates").checked_add(1).expect("bounded delegates"),
    );
    let admission = tasks::CompoundAdmission::new(&core.tasks, 0);
    let party = Party { request, person, project, role: core.people.role(person, project) };
    for &delegate in &row.delegates {
        let Some(child) = admission.task(delegate) else { continue };
        if child.requester != tasks::Party::Task(task) {
            continue;
        }
        let person_funded = if let tasks::Funder::Pool { project: funded, person: funder, .. } = child.funder {
            funded == project && funder == person
        } else {
            false
        };
        let move_it = (standing || child.work == delegate && person_funded)
            && core
                .move_admit(party.task(delegate), env.limits.tasks.tree_tasks, env.limits.tasks.depth, &admission)
                .is_ok();
        let operation = if move_it {
            tasks::Operation::Move(tasks::Move { task: delegate, reason: reason.clone() })
        } else {
            tasks::Operation::Cancel(tasks::Cancel {
                task: delegate,
                grace: None,
                message: None,
                reason: reason.clone(),
            })
        };
        operations.push(operation).expect("one per delegate");
    }
    operations
        .push(tasks::Operation::Cancel(tasks::Cancel { task, grace, message: None, reason }))
        .expect("conversation after delegates");
    work.push(Work::CloseForPerson {
        request,
        task,
        operations,
        context: tasks::CompoundContext {
            by: tasks::Party::Deployment { project },
            project,
            period: core.period(project),
            pool_budget: core.pool_budget(project, person),
            period_budget: core.period_budget(project),
        },
    });
    Ok(())
}

pub(crate) fn apply_close(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    task: u64,
    mut operations: List<tasks::Operation>,
    context: tasks::CompoundContext,
) -> Queue<Output> {
    let count = operations.len();
    let previous = core.counters.deployment().messages;
    if core.counters.loading() || previous.checked_add(u64::from(count)).is_none() {
        let mut out = Queue::uncapped();
        super::super::children::append_people(
            core,
            env,
            people::Event::Decided {
                request,
                outcome: people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic }),
            },
            &mut out,
        );
        return out;
    }
    let first_message = previous.checked_add(1).expect("the close includes its own cancel");
    for at in 0..count {
        let operation = operations.get_mut(at).expect("bounded operation position");
        if let tasks::Operation::Cancel(tasks::Cancel { grace: Some(_), message, .. }) = operation {
            *message = Some(first_message.checked_add(u64::from(at)).expect("close message numbers preflighted"));
        }
    }
    let request = core.flights.fly_person_task(
        request,
        PersonTaskRoute::Compound { project: context.project, operations: count, first_message },
    );
    let event = tasks::Event::CloseForPerson { reply_to: ReplyTo::new(request), task, operations, context };
    let mut child = Queue::uncapped();
    super::super::step::step_tasks(core, env, event, &mut child);
    // The compound applies all operations before Done, or none on refusal.
    // Keep its numbers before routing outputs that can allocate more.
    if let Some(tasks::Request::Done { .. }) = child.iter().next_back() {
        for _ in 0..count {
            let _number = crate::fresh(&mut core.counters, crate::Family::Message).expect("close messages preflighted");
        }
    }
    crate::effects::resources::resume(core, work);
    let mut out = super::super::task::tag_task_outputs(core, env, child);
    crate::admission::deletion::advance(core, env, &mut out);
    out
}
