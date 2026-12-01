//! Refused task continuations and their party or named-call answers
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{
    CallPart, Core, Limits, Output, PersonProposalRoute, PersonTaskRoute, RoutedCall,
    routing::{
        children::append_people,
        flight::{Flight, Internal},
        refusals::{person_message_refusal, person_move_refusal, person_problem_refusal},
        run::calls::call_decision,
    },
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

pub(crate) fn procedure_refused(
    core: &mut Core,
    task: u64,
    step: u64,
    problem: tasks::Problem,
    out: &mut Queue<Output>,
) {
    crate::routing::effect::procedure::append_problem(core, task, step, problem, out);
}

pub(crate) fn compound_refused(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    at: u32,
    problem: tasks::Problem,
    out: &mut Queue<Output>,
) {
    let request = reply_to.into_token();
    let flight = core.land_task(request);
    if let Some(Flight::Internal(Internal::Deletion { project })) = flight {
        crate::admission::deletion::compound_done(core, project);
        return;
    }
    let Some(Flight::PersonTask { request, route: PersonTaskRoute::Compound { .. } }) = flight else {
        return;
    };
    let outcome = crate::routing::refusals::compound_problem_refusal(core, problem, at);
    append_people(core, env, people::Event::Decided { request, outcome }, out);
}

pub(crate) fn refused(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    problem: tasks::Problem,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let token = reply_to.into_token();
    core.tasks.unpin_reports(token);
    if let Some(flight) = core.land_task(token) {
        refuse_flight(core, env, token, flight, problem, pending, out);
        return;
    }
    if crate::routing::run::claim::discard(core, token.raw(), out) {
        let mut follow = Queue::uncapped();
        let event = crate::routing::run::preparation::preparation_failure(
            token.raw(),
            crate::routing::run::claim::failure(),
            out,
        );
        crate::routing::step::step_tasks(core, env, event, &mut follow);
        for _ in 0..follow.len() {
            pending.push(follow.pop().expect("failed preparation output count"));
        }
        return;
    }
    out.push(Output::Port(Request::Now(Peer::Application(application::Out::RequestRefused {
        request: token,
        problem,
    }))));
}

/// A priced terminal declined by tasks becomes an unpriced invalid ending.
fn answer_refused(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    problem: tasks::Problem,
    pending: &mut Queue<tasks::Request>,
) {
    if problem.task == Some(task)
        && core.current_proof(task, attempt)
        && core.committed_terminal(task, attempt).is_none()
    {
        let proof = core.proofs.get_mut(&task).expect("answer proof reserved");
        let end = tasks::End::Failed(tasks::Class::Invalid);
        proof.terminal = Some(crate::TerminalRecord {
            task,
            attempt,
            cumulative: match proof.turn {
                Some(turn) => turn.cumulative,
                None => 0,
            },
            end: end.clone(),
        });
        let token = core.internal(Internal::Acknowledge);
        super::follow(
            core,
            env,
            tasks::Event::Activation {
                reads_project: false,
                reply_to: ReplyTo::new(token),
                task,
                attempt,
                end,
                saved: None,
                cause: tasks::Cause::Unpriced,
            },
            pending,
        );
    }
}

fn refuse_flight(
    core: &mut Core,
    env: &Env<Limits>,
    token: Token,
    flight: Flight,
    problem: tasks::Problem,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    match flight {
        Flight::Delegating { request, route: (key, _, _, _) } => {
            call_decision(core, out, ReplyTo::new(request), key, CallPart::DelegationRefused(problem));
        }
        Flight::Saying { request, .. } => {
            let outcome = person_message_refusal(core, problem);
            append_people(core, env, people::Event::Decided { request, outcome }, out);
        }
        Flight::Goal { request, .. } | Flight::PersonTask { request, .. } | Flight::Made { request, .. } => {
            drop(core.take_settings_offering(Some(request)));
            let outcome = person_problem_refusal(core, problem);
            append_people(core, env, people::Event::Decided { request, outcome }, out);
        }
        Flight::Moving { request, .. } => {
            let outcome = person_move_refusal(core, problem);
            append_people(core, env, people::Event::Decided { request, outcome }, out);
        }
        Flight::PersonProposal(route) => {
            let request = match route {
                PersonProposalRoute::Deciding { request, .. } | PersonProposalRoute::Accepting { request, .. } => {
                    request
                }
            };
            let outcome = person_move_refusal(core, problem);
            append_people(core, env, people::Event::Decided { request, outcome }, out);
        }
        Flight::ProcedureProposal { owner, route } => {
            let event = crate::effects::procedure_proposed(core, out, owner, route, false);
            super::follow(core, env, event, pending);
        }
        Flight::Call { request, route, effect } => call_refused(core, request, route, effect, problem, out),
        Flight::Internal(Internal::Deletion { project }) => {
            crate::admission::deletion::compound_done(core, project);
        }
        Flight::Internal(Internal::Repair { number }) => {
            for &connector in core.connector_recipients.resources.as_ref() {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Resources(contract::resources::Ask::RepairRefused {
                        repair: problem.task,
                        number,
                        why: problem.why,
                    }),
                )));
            }
        }
        Flight::Internal(Internal::Delegate | Internal::Acknowledge) => {
            for &connector in core.connector_recipients.resources.as_ref() {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Resources(contract::resources::Ask::DelegateRefused { task: problem.task }),
                )));
            }
        }
        Flight::Internal(Internal::Answer { task, attempt }) => {
            answer_refused(core, env, task, attempt, problem, pending);
        }
        Flight::Internal(Internal::PersonQuestion(making)) => {
            super::super::connectors::questions::refused(core, out, making, problem);
        }
        Flight::Internal(Internal::Admission) => {
            out.push(Output::Port(Request::Now(Peer::Application(application::Out::RequestRefused {
                request: token,
                problem,
            }))));
        }
        Flight::Internal(Internal::MoveStanding)
        | Flight::Party { .. }
        | Flight::PartyPart { .. }
        | Flight::EndedMark { .. }
        | Flight::Key { .. }
        | Flight::Application { .. }
        | Flight::Watch { .. }
        | Flight::ResultRead(_)
        | Flight::CreatingInputs { .. }
        | Flight::Creating { .. }
        | Flight::AwaitingResources(_)
        | Flight::CreatingDelegates { .. }
        | Flight::EffectStaging
        | Flight::Effect { .. }
        | Flight::Note(_)
        | Flight::ProcedureCreation { .. }
        | Flight::SettingsOffering { .. }
        | Flight::Retired
        | Flight::PersonEscalation(_) => {}
    }
}

fn call_refused(
    core: &mut Core,
    request: Token,
    route: RoutedCall,
    effect: Option<(u16, Token)>,
    problem: tasks::Problem,
    out: &mut Queue<Output>,
) {
    if let Some((connector, owner)) = effect {
        let RoutedCall::Propose { key, .. } = route else { unreachable!("staged effect belongs to its proposal") };
        let project = match core.tasks.task(key.task) {
            Some(row) => Some(row.project),
            None => None,
        };
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Effects(contract::effects::Ask::Drop {
                roster: crate::effects::effect_roster(core, project),
                owner,
                answer: authority::Answer::Refuse,
                findings: Box::new([]),
                why: crate::effects::connector::EffectRefusal::Proposal,
            }),
        )));
    }
    let (key, part) = match route {
        RoutedCall::Message(key)
        | RoutedCall::Introduce(key)
        | RoutedCall::MarkRead(key)
        | RoutedCall::RecordNote { key, .. } => (key, CallPart::MessageRefused(problem)),
        RoutedCall::Control { key, target, .. } => {
            let part = if let tasks::Refusal::HoldOwner { hold } = problem.why {
                let row = core.tasks.placed_hold(hold).expect("owner refusal names retained hold");
                CallPart::HoldOwner {
                    task: target,
                    hold,
                    revision: row.revision,
                    owner: crate::admission::roles::hold_owner(row.owner),
                }
            } else {
                CallPart::ControlRefused(problem)
            };
            (key, part)
        }
        RoutedCall::Escalation { key, .. } => (key, CallPart::EscalationRefused(problem)),
        RoutedCall::Propose { key, .. }
        | RoutedCall::Decide { key, .. }
        | RoutedCall::Withdraw { key, .. }
        | RoutedCall::Accepting { key, .. } => (key, CallPart::ProposalRefused(problem)),
        RoutedCall::Subscribe { key, topic, .. } | RoutedCall::Unsubscribe { key, topic, .. } => {
            call_decision(core, out, ReplyTo::new(request), key, CallPart::SubscriptionRefused(problem));
            if let Some((connector, _)) = topic {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Topics(contract::topics::Ask::Refused { request }),
                )));
            }
            return;
        }
    };
    call_decision(core, out, ReplyTo::new(request), key, part);
}
