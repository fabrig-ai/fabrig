//! Successful task continuations and their named-call terminals
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::Request;
use crate::{
    CallPart, Core, GoalRoute, Limits, Output, PersonProposalRoute, PersonTaskRoute, RoutedCall,
    routing::{children::append_people, flight::Flight, run::calls::call_decision},
};
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

pub(crate) fn done(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    if let Some(flight) = core.flights.land_task_answer(reply_to.into_token()) {
        complete(core, env, flight, pending, out);
    }
}

#[expect(clippy::too_many_lines, reason = "exhaustive routing of the tasks child's completed flights")]
pub(crate) fn complete(
    core: &mut Core,
    env: &Env<Limits>,
    flight: Flight,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    match flight {
        Flight::Claim(claim) => crate::routing::run::claim::done(core, *claim, out),
        Flight::Internal(crate::routing::flight::Internal::Deletion { project }) => {
            crate::admission::deletion::compound_done(core, project);
        }
        Flight::PersonTask { request, route } => {
            let outcome = match route {
                PersonTaskRoute::Compound { project, operations, first_message } => {
                    people::Outcome::Compound { project, operations, first_message }
                }
                PersonTaskRoute::Take(task) => people::Outcome::PersonTaken { task },
                PersonTaskRoute::PoolSet { project, person } => people::Outcome::PoolSet { project, person },
                PersonTaskRoute::HandBack(task) => people::Outcome::PersonHandedBack { task },
                PersonTaskRoute::Answer(task) => people::Outcome::PersonAnswered { task },
                PersonTaskRoute::Leave(task) => people::Outcome::Left { task },
                PersonTaskRoute::Stop(task) => people::Outcome::Stopped { task },
                PersonTaskRoute::Conclude(task) => people::Outcome::Concluded { task },
                PersonTaskRoute::Cancel(task) => people::Outcome::Cancelled { task },
                PersonTaskRoute::Release(task) => people::Outcome::Released { task },
                PersonTaskRoute::Amended { task, released } => people::Outcome::Amended { task, released },
                PersonTaskRoute::Lift(_) => return,
            };
            append_people(core, env, people::Event::Decided { request, outcome }, out);
        }
        Flight::Moving { request, task } => {
            append_people(core, env, people::Event::Decided { request, outcome: people::Outcome::Moved { task } }, out);
        }
        Flight::ProcedureProposal { owner, route } => {
            let event = crate::effects::procedure_proposed(core, out, owner, route, true);
            super::follow(core, env, event, pending);
        }
        Flight::Goal { request, route: GoalRoute::Accepting { proposer, proposal, by } } => {
            let token = core.flights.fly_goal(request, GoalRoute::Deciding { proposer, proposal, by });
            super::follow(
                core,
                env,
                tasks::Event::DecidePersonProposal {
                    reply_to: ReplyTo::new(token),
                    proposer,
                    proposal,
                    by: tasks::Party::Person(by),
                    message: None,
                    decision: tasks::ProposalDecision::Accept,
                    revision: None,
                },
                pending,
            );
        }
        Flight::PersonProposal(PersonProposalRoute::Accepting {
            request, person, proposer, proposal, message, ..
        }) => {
            let token = core.flights.fly_person_proposal(PersonProposalRoute::Deciding {
                request,
                proposer,
                proposal,
                by: person,
                moved: None,
                given: None,
            });
            super::follow(
                core,
                env,
                tasks::Event::DecideProposal {
                    reply_to: ReplyTo::new(token),
                    proposer,
                    proposal,
                    message: Some(message),
                    by: tasks::Party::Person(person),
                    decision: tasks::ProposalDecision::Accept,
                },
                pending,
            );
        }
        Flight::Call { request, route, effect } => call_done(core, env, request, route, effect, pending, out),
        Flight::Goal { .. }
        | Flight::PersonProposal(_)
        | Flight::Made { .. }
        | Flight::PersonEscalation(_)
        | Flight::Internal(_)
        | Flight::Delegating { .. }
        | Flight::Saying { .. }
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
        | Flight::PublicAnswer { .. }
        | Flight::ResumePublic { .. }
        | Flight::ResumeHost { .. }
        | Flight::ResumeStart(_)
        | Flight::Retired => {}
    }
}

fn call_done(
    core: &mut Core,
    env: &Env<Limits>,
    request: Token,
    route: RoutedCall,
    effect: Option<(u16, Token)>,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let (key, part) = match route {
        RoutedCall::Propose { key, proposal } => {
            if let Some((connector, owner)) = effect {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Effects(contract::effects::Ask::KeepProposal {
                        owner,
                        proposal,
                        task: key.task,
                        project: core.tasks.task(key.task).expect("proposing task exists").project,
                    }),
                )));
            }
            let tasks::ProposalState::Pending { holder, .. } =
                core.tasks.proposal(key.task, proposal).expect("admitted proposal").state
            else {
                core.calls.release_pending_call(key);
                return;
            };
            (key, CallPart::Proposed { proposal, holder })
        }
        RoutedCall::Introduce(key) => (key, CallPart::Introduced),
        RoutedCall::Control { key, target, revised } => {
            let part = if revised {
                let revision = core.tasks.task(target).expect("controlled task exists").revisions.spec;
                CallPart::Revised { task: target, revision }
            } else {
                CallPart::Controlled
            };
            (key, part)
        }
        RoutedCall::Accepting { key, proposer, proposal, message } => {
            let token = core.flights.fly_call(request, RoutedCall::Decide { key, proposal });
            super::follow(
                core,
                env,
                tasks::Event::DecideProposal {
                    reply_to: ReplyTo::new(token),
                    proposer,
                    proposal,
                    message: Some(message),
                    by: tasks::Party::Task(key.task),
                    decision: tasks::ProposalDecision::Accept,
                },
                pending,
            );
            return;
        }
        RoutedCall::Subscribe { key, subscription, topic } => {
            if let Some((connector, topic)) = topic {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Topics(contract::topics::Ask::Subscribed { request, key, subscription, topic }),
                )));
            }
            (key, CallPart::Subscribed { subscription })
        }
        RoutedCall::Unsubscribe { key, subscription, topic, timer } => {
            if !timer {
                core.tasks.break_quiet_wake(key.task, key.attempt);
            }
            if let Some((connector, topic)) = topic {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Topics(contract::topics::Ask::Unsubscribed { request, key, subscription, topic }),
                )));
            }
            (key, CallPart::Unsubscribed)
        }
        RoutedCall::Message(_)
        | RoutedCall::MarkRead(_)
        | RoutedCall::RecordNote { .. }
        | RoutedCall::Decide { .. }
        | RoutedCall::Withdraw { .. }
        | RoutedCall::Escalation { .. } => return,
    };
    call_decision(core, out, ReplyTo::new(request), key, part);
}
