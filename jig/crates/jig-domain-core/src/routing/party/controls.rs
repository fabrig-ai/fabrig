//! Party task controls, amendments, messages, answers and moves routed to tasks
//! under current authority (`domain/people/acts.md`, section 1).

use crate::loads::point::{self, Point};
use crate::{
    Core, Limits, PersonTaskRoute,
    routing::{
        Work,
        party::dispatch::{Amendment, Control, Party, Routed},
        refusals::pool_refused,
    },
};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, ReplyTo};

#[expect(clippy::too_many_arguments, reason = "the keyed act carries its task, project and optional charter")]
pub(super) fn amend_standing(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    request: skein_lib::Token,
    project: u32,
    task: u64,
    change: people::Amendment,
    charter: Option<jig_domain_contract::recipes::Name>,
    evidence: super::amendment_reads::Evidence,
) {
    if !core.open_project(project) {
        return pool_refused(&mut routed.work, request, people::Refusal::Unknown);
    }
    let Some(row) = core.tasks.task(task) else {
        return crate::routing::run::results::closed_subject(core, &mut routed.work, request, project, task);
    };
    if row.project != project {
        return pool_refused(&mut routed.work, request, people::Refusal::Unknown);
    }
    let tasks::Party::Person(person) = row.requester else {
        return pool_refused(&mut routed.work, request, people::Refusal::NotOffered);
    };
    let role = core.people.role(person, project);
    amend_route(
        core,
        env,
        routed,
        Party { request, person, project, role },
        Amendment {
            task,
            revision: 0,
            release: None,
            change,
            standing: Some(super::dispatch::StandingAmendment { charter }),
        },
        evidence,
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "ordinary and standing amendments share the admission and dependency continuation"
)]
pub(crate) fn amend_route(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    edit: Amendment,
    evidence: super::amendment_reads::Evidence,
) {
    let Party { request, person, project, .. } = party;
    let Amendment { task, revision, change: amendment, release, standing } = &edit;
    let (task, revision, release) = (*task, *revision, *release);
    let mut binding = None;
    if let Some(standing) = standing {
        if !core.open_project(project) {
            return pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        }
        let Some(row) = core.tasks.task(task) else {
            return crate::routing::run::results::closed_subject(core, &mut routed.work, request, project, task);
        };
        if row.project != project {
            return pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        }
        if row.flags.ended_by != tasks::EndedBy::Standing
            || row.requester != tasks::Party::Person(person)
            || amendment.name.is_some()
        {
            return pool_refused(&mut routed.work, request, people::Refusal::NotOffered);
        }
        if let Some(name) = &standing.charter {
            let reference = tasks::CharterRef::Project(name.clone());
            let Ok(Some(resolved)) = core.bind_recipe_member(
                &env.limits,
                project,
                row.executor(),
                tasks::CharterScope::Project,
                Some(&reference),
                None,
                None,
                None,
            ) else {
                return pool_refused(&mut routed.work, request, people::Refusal::NotOffered);
            };
            binding = Some(resolved);
        }
    }
    if let Some(next) = super::amendment_reads::missing(
        core,
        &env.limits.tasks,
        tasks::Party::Person(person),
        task,
        amendment.dependencies.as_deref(),
        &evidence,
    ) {
        crate::routing::run::results::wait(
            core,
            &mut routed.work,
            &mut routed.out,
            next,
            super::amendment_reads::AmendmentRead {
                replay: super::amendment_reads::Replay::Person { request, person, project, edit },
                evidence,
            },
        );
        return;
    }
    let Amendment { change, standing, .. } = edit;
    let Some(mut amendment) =
        crate::admission::amendments::translate(change, core.kept_models(task), &env.limits.tasks)
    else {
        pool_refused(&mut routed.work, request, people::Refusal::Limit { which: people::LimitKind::Words });
        return;
    };
    let stop_run = match crate::acts::bounds::amendment_admit_with_places(
        core,
        party.task(task),
        &amendment,
        env.limits.tasks.depth,
        &env.limits.tasks,
        evidence.places.as_slice(),
    ) {
        Ok(admitted) => admitted,
        Err(why) => {
            pool_refused(&mut routed.work, request, why);
            return;
        }
    };
    if standing.is_none()
        && let Err(why) = core.party_amend_revision(task, revision, &amendment)
    {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    if let Err(why) = amend_release_admit(core, person, task, release) {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    amendment.release = release;
    let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        pool_refused(&mut routed.work, request, people::Refusal::Limit { which: people::LimitKind::Arithmetic });
        return;
    };
    let released = match core.tasks.task(task).expect("amend admission found task").phase {
        tasks::Phase::Held { .. } => release.is_some(),
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
    };
    let current = core.tasks.task(task).expect("amend admission found task");
    let giver = tasks::Funder::Pool { project: current.project, person, period: core.period(current.project) };
    let funder = crate::routing::amendment_funder(core, &current.authority, &amendment, giver);
    if funder.is_some() {
        let (period, pool) = core.open_person_pool(current.project, person);
        for event in [period, pool].into_iter().flatten() {
            routed.work.push(Work::Tasks(event));
        }
    }
    let request = core.flights.fly_person_task(request, PersonTaskRoute::Amended { task, released });
    let operation = tasks::Amend { funder, task, message, stop_run, amendment: Box::new(amendment) };
    let places = evidence.places.into_boxed();
    let reply_to = ReplyTo::new(request);
    let by = tasks::Party::Person(person);
    let event = if standing.is_some() {
        tasks::Event::AmendStanding { reply_to, by, operation, places, reads_project: false, binding }
    } else {
        tasks::Event::Amend { reply_to, by, operation, places, reads_project: false }
    };
    routed.work.push(Work::Tasks(event));
}

pub(crate) fn person_task_request(
    core: &mut Core,
    limits: &Limits,
    routed: &mut Routed,
    party: Party,
    action: crate::admission::person_task::Action,
) {
    let request = party.request;

    let task = action.task();
    if core.tasks.task(task).is_none() {
        point::party(core, limits, routed, request, Point::PersonTask { party, task });
        return;
    }
    match core.person_task(party, action) {
        Ok(event) => routed.work.push(Work::Tasks(event)),
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn stop_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    reason: Box<[u8]>,
) {
    let Party { request, person, project, .. } = party;

    match core.control_admit(
        party.task(task),
        Control::Stop,
        &env.limits.tasks,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    ) {
        Ok(task) => {
            let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                routed.work.push(Work::People(people::Event::Decided {
                    request,
                    outcome: people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic }),
                }));
                return;
            };
            let request = core.flights.fly_person_task(request, PersonTaskRoute::Stop(task));
            routed.work.push(Work::Tasks(tasks::Event::Place {
                reply_to: ReplyTo::new(request),
                hold: tasks::PlacedHold {
                    number,
                    project,
                    owner: tasks::Owner::Party { person },
                    mode: tasks::Mode::Stop,
                    scope: tasks::Scope::Subtree { task },
                    reason,
                    placed_at: env.wall.as_nanos() / 1_000_000,
                    revision: 1,
                    exempt: Box::new([]),
                    lifted: false,
                },
            }));
        }
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

/// Concluding uses a cancel's tree reach, without cancelling any work (gatherings.md, 3).
pub(crate) fn conclude_request(core: &mut Core, env: &Env<Limits>, routed: &mut Routed, party: Party, task: u64) {
    if core.tasks.task(task).is_none() {
        crate::routing::run::results::conclude(core, &mut routed.work, party, task);
        return;
    }
    let admitted = core.control_admit(
        party.task(task),
        Control::Cancel { reason_len: 0, grace: None },
        &env.limits.tasks,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    );
    if let Err(why) = admitted {
        pool_refused(&mut routed.work, party.request, why);
        return;
    }
    let row = core.tasks.task(task).expect("admitted task");
    match &row.phase {
        tasks::Phase::Closing(closing) if row.concluded().is_none() => {
            pool_refused(&mut routed.work, party.request, crate::routing::refusals::ended(&closing.ending));
            return;
        }
        tasks::Phase::Ended(ending) => {
            pool_refused(&mut routed.work, party.request, crate::routing::refusals::ended(ending));
            return;
        }
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {}
    }
    if row.executor() != (tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING }) {
        pool_refused(
            &mut routed.work,
            party.request,
            people::Refusal::NotWellFormed { at: 0, why: people::Malformed::EndedBy },
        );
        return;
    }
    let request = core.flights.fly_person_task(party.request, PersonTaskRoute::Conclude(task));
    routed.work.push(Work::Tasks(tasks::Event::Conclude { reply_to: ReplyTo::new(request), by: party.person, task }));
}

pub(crate) fn cancel_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    reason: Box<[u8]>,
    grace: Option<skein_lib::Duration>,
) {
    let Party { request, person, .. } = party;

    let admitted = core.control_admit(
        party.task(task),
        Control::Cancel { reason_len: reason.len(), grace },
        &env.limits.tasks,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    );
    match admitted {
        Ok(task) => {
            let message = if grace.is_some() {
                let Some(message) = crate::fresh(&mut core.counters, crate::Family::Message) else {
                    pool_refused(
                        &mut routed.work,
                        request,
                        people::Refusal::Limit { which: people::LimitKind::Arithmetic },
                    );
                    return;
                };
                Some(message)
            } else {
                None
            };
            let request = core.flights.fly_person_task(request, PersonTaskRoute::Cancel(task));
            routed.work.push(Work::Tasks(tasks::Event::Cancel {
                reply_to: ReplyTo::new(request),
                by: tasks::Party::Person(person),
                operation: tasks::Cancel { task, reason, grace, message },
            }));
        }
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn release_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    revision: u64,
    again: Option<bool>,
) {
    let Party { request, person, .. } = party;

    match core.control_admit(
        party.task(task),
        Control::Release { again },
        &env.limits.tasks,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    ) {
        Ok(task) => {
            let message = match core.release_admit(task, revision, again) {
                Ok(message) => message,
                Err(why) => {
                    pool_refused(&mut routed.work, request, why);
                    return;
                }
            };
            let request = core.flights.fly_person_task(request, PersonTaskRoute::Release(task));
            routed.work.push(Work::Tasks(tasks::Event::Release {
                reply_to: ReplyTo::new(request),
                by: tasks::Party::Person(person),
                operation: tasks::Release { task, revision: None, again, message },
            }));
        }
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn measure_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    revision: u64,
) {
    if let Err(why) = measure_admit(core, &env.limits, party, task, revision) {
        return pool_refused(&mut routed.work, party.request, why);
    }
    let request = core.flights.fly_person_task(party.request, PersonTaskRoute::Release(task));
    routed.work.push(Work::Tasks(tasks::Event::Measure {
        reply_to: ReplyTo::new(request),
        by: tasks::Party::Person(party.person),
        task,
    }));
}

fn measure_admit(core: &Core, limits: &Limits, party: Party, task: u64, revision: u64) -> Result<(), people::Refusal> {
    if let Err(why) = core.control_admit(
        party.task(task),
        Control::Measure,
        &limits.tasks,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    ) {
        // The escalation's current holder may decide even without a tree reference.
        let Some(context) = core.tasks.escalation(task) else { return Err(why) };
        if context.project != party.project || !Core::escalation_standing(&context, party.person, party.role) {
            return Err(why);
        }
        crate::acts::escalation(core, limits, party.person, crate::acts::Act::Release, task)?;
    }
    let row = core.tasks.task(task).ok_or(people::Refusal::Unknown)?;
    if !row.offers_measure() {
        return Err(people::Refusal::NotOffered);
    }
    match &row.phase {
        tasks::Phase::Held { .. } => core.hold_revision(task, revision),
        tasks::Phase::Waiting | tasks::Phase::Active(_) => Err(people::Refusal::NotWaiting),
        tasks::Phase::Closing(closing) => Err(crate::routing::refusals::ended(&closing.ending)),
        tasks::Phase::Ended(ending) => Err(crate::routing::refusals::ended(ending)),
    }
}

pub(crate) fn say_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    words: Box<[u8]>,
) {
    let Party { request, person, project, .. } = party;

    match core.person_message(
        &env.limits,
        crate::PersonMessage { request, person, project, task, question: None, words, at: env.wall },
    ) {
        Ok(event) => routed.work.push(Work::Tasks(event)),
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn answer_question_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    question: u64,
    words: Box<[u8]>,
) {
    let Party { request, person, project, .. } = party;

    match core.person_message(
        &env.limits,
        crate::PersonMessage { request, person, project, task, question: Some(question), words, at: env.wall },
    ) {
        Ok(event) => routed.work.push(Work::Tasks(event)),
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn move_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    reason: Box<[u8]>,
) {
    let Party { request, person, project, .. } = party;

    match core.move_admit(
        party.task(task),
        env.limits.tasks.tree_tasks,
        env.limits.tasks.depth,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
    ) {
        Ok(()) => {
            let token = core.flights.fly(crate::routing::flight::Flight::Moving { request, task });
            routed.work.push(Work::Tasks(tasks::Event::Move {
                operation: tasks::Move { task, reason },
                reply_to: ReplyTo::new(token),
                person,
                period: core.period(project),
                pool_budget: core.pool_budget(project, person),
                period_budget: core.period_budget(project),
            }));
        }
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn lift_request(
    core: &mut Core,
    routed: &mut Routed,
    party: Party,
    hold: u64,
    revision: u64,
    with_tasks: bool,
) {
    let Party { request, person, .. } = party;

    let admission = lift_admit(core, person, hold, revision);
    match admission {
        Ok(()) => {
            let request = core.flights.fly_person_task(request, PersonTaskRoute::Lift(hold));
            routed.work.push(Work::Tasks(tasks::Event::Lift {
                reply_to: ReplyTo::new(request),
                by: tasks::Party::Person(person),
                hold,
                revision,
                with_tasks,
            }));
        }
        Err(why) => pool_refused(&mut routed.work, request, why),
    }
}
fn lift_admit(core: &Core, person: u64, hold: u64, revision: u64) -> Result<(), people::Refusal> {
    let hold = core.tasks.placed_hold(hold).ok_or(people::Refusal::Unknown)?;
    if core.people.role(person, hold.project).is_none() {
        return Err(people::Refusal::Unknown);
    }
    if hold.revision != revision {
        return Err(people::Refusal::Moved { now: people::Moved::PlacedHold { revision: hold.revision } });
    }
    core.party_hold_admit(person, hold)
}

fn amend_release_admit(core: &Core, person: u64, task: u64, release: Option<u64>) -> Result<(), people::Refusal> {
    let Some(revision) = release else { return Ok(()) };
    core.hold_revision(task, revision)?;
    match core.tasks.task(task).expect("amend admission found task").phase {
        tasks::Phase::Held { why: tasks::Hold::Uncertain { .. }, .. } => {
            return Err(people::Refusal::Authority {
                proposable: None,
                lacking: people::Lack::Again { required: true },
            });
        }
        tasks::Phase::Held { .. }
        | tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_) => {}
    }
    if let Some(hold) = core.tasks.placed_on(task) {
        core.party_hold_admit(person, hold)?;
    }
    Ok(())
}

pub(crate) fn talk_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    task: u64,
    words: Box<[u8]>,
) {
    let Party { request, person, project, .. } = party;
    match core.person_talk(
        &env.limits,
        crate::PersonMessage { request, person, project, task, question: None, words, at: env.wall },
    ) {
        Ok(event) => routed.work.push(Work::Tasks(event)),
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn leave_request(core: &mut Core, routed: &mut Routed, party: Party, task: u64) {
    let maintainer = match party.role {
        Some(people::Role::Owner | people::Role::Maintainer) => true,
        Some(people::Role::Member | people::Role::Observer | people::Role::Policy { .. }) | None => false,
    };
    let token = core.flights.fly_person_task(party.request, PersonTaskRoute::Leave(task));
    routed.work.push(Work::Tasks(tasks::Event::Leave {
        reply_to: ReplyTo::new(token),
        project: party.project,
        task,
        party: party.person,
        maintainer,
    }));
}
