//! Escalation choices and held-recipient routing
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{
    CallPart, Core, CoreRecord, EscalationDecisionRecord, Limits, Output, Record, RoutedCall, Write,
    routing::{children::append_people, flight::Flight, run::calls::call_decision},
};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn escalation_decided(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    task: u64,
    revision: u64,
    outcome: tasks::EscalationOutcome,
    out: &mut Queue<Output>,
) {
    let token = reply_to.into_token();
    let flight = match core.flights.land_task(token) {
        Some(Flight::PersonEscalation(flight)) => flight,
        Some(Flight::Call {
            request,
            route: RoutedCall::Escalation { key, task: named, revision: current, passed_up },
            ..
        }) => {
            assert!(task == named && revision == current, "exact task escalation terminal");
            call_decision(
                core,
                out,
                ReplyTo::new(request),
                key,
                match outcome {
                    tasks::EscalationOutcome::Passed { .. } if passed_up => CallPart::PassedUp { task },
                    tasks::EscalationOutcome::Released
                    | tasks::EscalationOutcome::Rejected
                    | tasks::EscalationOutcome::Passed { .. }
                    | tasks::EscalationOutcome::Stale
                    | tasks::EscalationOutcome::NoFurther
                    | tasks::EscalationOutcome::Limit => CallPart::EscalationDecided { task, revision, outcome },
                },
            );
            return;
        }
        _ => return,
    };
    complete_escalation(core, env, flight, (task, revision), outcome, out);
}

fn complete_escalation(
    core: &mut Core,
    env: &Env<Limits>,
    flight: crate::routing::PersonEscalation,
    identity: (u64, u64),
    outcome: tasks::EscalationOutcome,
    out: &mut Queue<Output>,
) {
    let (task, revision) = identity;
    assert!(flight.task == task && flight.revision == revision, "exact held choice terminal");
    let Some(choice) = escalation_outcome(core, env, &flight, outcome, out) else { return };
    if let Some(operation) = flight.notice {
        assert_eq!(outcome, tasks::EscalationOutcome::Rejected, "only a successful rejection delivers words");
        let reply_to = ReplyTo::new(core.flights.fly(Flight::Retired));
        crate::routing::children::append_tasks(
            core,
            env,
            tasks::Event::AuthorizedMessage { reply_to, project: flight.project, operation },
            out,
        );
    }
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::EscalationDecision(
        EscalationDecisionRecord {
            project: flight.project,
            requester: flight.requester,
            task,
            revision,
            by: flight.person,
            at: env.wall,
            decision: flight.decision,
        },
    ))))));
    append_people(
        core,
        env,
        people::Event::Decided {
            request: flight.request,
            outcome: people::Outcome::EscalationDecided { task, revision, by: flight.person, at: env.wall, choice },
        },
        out,
    );
}

fn escalation_outcome(
    core: &mut Core,
    env: &Env<Limits>,
    flight: &crate::routing::PersonEscalation,
    outcome: tasks::EscalationOutcome,
    out: &mut Queue<Output>,
) -> Option<people::EscalationChoice> {
    let (task, revision) = (flight.task, flight.revision);
    match outcome {
        tasks::EscalationOutcome::Released => Some(people::EscalationChoice::Released),
        tasks::EscalationOutcome::Rejected => Some(people::EscalationChoice::Rejected),
        tasks::EscalationOutcome::Passed { .. } => Some(people::EscalationChoice::Passed),
        tasks::EscalationOutcome::NoFurther => {
            append_people(
                core,
                env,
                people::Event::Decided {
                    request: flight.request,
                    outcome: people::Outcome::refused(people::Refusal::NoFurther),
                },
                out,
            );
            None
        }
        tasks::EscalationOutcome::Limit => {
            append_people(
                core,
                env,
                people::Event::Decided {
                    request: flight.request,
                    outcome: people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Words }),
                },
                out,
            );
            None
        }
        tasks::EscalationOutcome::Stale => {
            let party = crate::routing::party::dispatch::Party {
                request: flight.request,
                person: flight.person,
                project: flight.project,
                role: None,
            };
            let point = crate::loads::point::Point::EscalationDecision { party, task, revision };
            if !crate::loads::try_point(core, &env.limits, out, point) {
                append_people(
                    core,
                    env,
                    people::Event::Decided {
                        request: party.request,
                        outcome: people::Outcome::Again(people::Again::Busy),
                    },
                    out,
                );
            }
            None
        }
    }
}

pub(crate) fn escalation_needed(
    core: &mut Core,
    env: &Env<Limits>,
    context: Box<tasks::EscalationContext>,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let mut follow = Queue::uncapped();
    if !core.route_waiting_escalation(env, &context, &mut follow) {
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::RestoreRefused))));
        return;
    }
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("escalation output count"));
    }
}

pub(crate) fn escalation_stalled(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    revision: u64,
    holder: tasks::EscalationHolder,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let Some(context) = core.tasks.escalation(task) else { return };
    let tasks::Escalation::Waiting { revision: current, holder: old, .. } = context.escalation else {
        return;
    };
    if current != revision || old != holder {
        return;
    }
    let role = core.people.role(context.requester, context.project);
    let Some(next) = core.escalation_recipient_after(&env.limits, &context, role, Some(holder)) else {
        return;
    };
    let Some(entry) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::RestoreRefused))));
        return;
    };
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(
        core,
        env,
        tasks::Event::RoutedEscalation { task, revision, holder: next, entry },
        &mut follow,
    );
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("stalled escalation output count"));
    }
}
