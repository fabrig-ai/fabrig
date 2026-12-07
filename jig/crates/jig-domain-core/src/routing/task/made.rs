//! Created batches routed to their owner, retaining accepted proposal evidence
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::Request;
use crate::{
    CallPart, Core, CoreRecord, GoalRoute, Limits, MadeRoute, Output, PersonProposalRoute, Record, RoutedCall, Write,
    routing::{
        children::append_people,
        flight::{Flight, Internal},
        run::calls::call_decision,
    },
};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Id, Queue, ReplyTo, Token, length::len_u64};

pub(crate) fn made(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    tasks: Box<[u64]>,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let Some((first, rest)) = tasks.split_first() else { return };
    let (first, last) = (*first, rest.last().copied().unwrap_or(*first));
    let batch = MadeBatch { numbers: tasks, first, last };
    match made_flight(core, env, reply_to.into_token(), batch, out) {
        MadeRoute::Internal => {}
        MadeRoute::Tasks(event) => {
            let mut follow = Queue::uncapped();
            crate::routing::step::step_tasks(core, env, *event, &mut follow);
            for _ in 0..follow.len() {
                pending.push(follow.pop().expect("made output count"));
            }
        }
        MadeRoute::Person { event, stubs, standing } => {
            if let Some((task, name)) = standing {
                core.tasks.record_standing_made(env.wall, task, name, pending);
            }
            for stub in stubs {
                let mut follow = Queue::uncapped();
                crate::routing::step::step_tasks(core, env, tasks::Event::RememberStub { stub }, &mut follow);
                for _ in 0..follow.len() {
                    pending.push(follow.pop().expect("stub output count"));
                }
            }
            append_people(core, env, *event, out);
        }
        MadeRoute::Delegated { request, key, tasks, stubs, given } => {
            for stub in stubs {
                let mut follow = Queue::uncapped();
                crate::routing::step::step_tasks(core, env, tasks::Event::RememberStub { stub }, &mut follow);
                for _ in 0..follow.len() {
                    pending.push(follow.pop().expect("stub output count"));
                }
            }
            call_decision(
                core,
                out,
                ReplyTo::new(request),
                key,
                CallPart::Delegated(crate::admission::as_allowed::made(&tasks, given, env.limits.tasks.batch)),
            );
        }
    }
}

// Only the task child's nonempty creation terminal reaches the routes below.
struct MadeBatch {
    numbers: Box<[u64]>,
    first: u64,
    last: u64,
}

fn made_flight(
    core: &mut Core,
    env: &Env<Limits>,
    token: Token,
    batch: MadeBatch,
    out: &mut Queue<Output>,
) -> MadeRoute {
    let id = Id::from_token(token);
    match core.flights.get_mut(id) {
        Some(Flight::Internal(Internal::PersonQuestion(making))) => {
            let (connector, request, task) = (making.connector, making.request, making.task);
            assert_eq!(batch.numbers.as_ref(), &[task], "one made question");
            core.flights.reclaim(id);
            super::super::connectors::questions::answer(out, connector, request, Ok(task));
            MadeRoute::Internal
        }
        Some(Flight::Goal { request, route: GoalRoute::Accepting { proposer, proposal, by } }) => {
            let (request, proposer, proposal, by) = (*request, *proposer, *proposal, *by);
            core.flights.reclaim(id);
            let row = core.tasks.person_proposal(proposer, proposal).expect("accepted party proposal");
            if let tasks::PersonAction::Batch(members) = &row.action {
                assert!(members.len() == batch.numbers.len(), "accepted batch length");
                for (member, number) in members.iter().zip(batch.numbers.iter()) {
                    assert!(member.number == *number, "accepted batch made");
                }
            }
            let token = core.flights.fly_goal(request, GoalRoute::Deciding { proposer, proposal, by });
            MadeRoute::Tasks(Box::new(tasks::Event::DecidePersonProposal {
                reply_to: ReplyTo::new(token),
                proposer,
                proposal,
                by: tasks::Party::Person(by),
                message: None,
                decision: tasks::ProposalDecision::Accept,
                revision: None,
            }))
        }
        Some(Flight::PersonProposal(PersonProposalRoute::Accepting {
            request,
            person,
            proposer,
            proposal,
            message,
            given,
        })) => {
            let (request, person, proposer, proposal, message, given) =
                (*request, *person, *proposer, *proposal, *message, *given);
            core.flights.reclaim(id);
            save_accepted_batch(core, env, out, batch, person, proposer, proposal);
            let token = core.flights.fly_person_proposal(PersonProposalRoute::Deciding {
                request,
                proposer,
                proposal,
                by: person,
                moved: None,
                given,
            });
            accept_task_proposal(token, proposer, proposal, message, tasks::Party::Person(person))
        }
        Some(Flight::Call { request, route: RoutedCall::Accepting { key, proposer, proposal, message }, .. }) => {
            let (request, key, proposer, proposal, message) = (*request, *key, *proposer, *proposal, *message);
            core.flights.reclaim(id);
            let token = core.flights.fly_call(request, RoutedCall::Decide { key, proposal });
            accept_task_proposal(token, proposer, proposal, message, tasks::Party::Task(key.task))
        }
        Some(Flight::Made { request, route }) => {
            let (request, first, given, stubs, by) = (
                *request,
                route.first,
                route.given,
                core::mem::replace(&mut route.stubs, Box::new([])),
                core::mem::replace(&mut route.by, crate::routing::CreationBy::Person),
            );
            core.flights.reclaim(id);
            MadeRoute::Person {
                stubs,
                standing: match by {
                    crate::routing::CreationBy::Person => None,
                    crate::routing::CreationBy::Standing { name } => Some((first, name)),
                },
                event: Box::new(people::Event::Decided {
                    request,
                    outcome: people::Outcome::Created { first, given, last: batch.last },
                }),
            }
        }
        Some(Flight::Delegating { request, route: (key, stubs, given, _) }) => {
            let (request, key, stubs, given) = (*request, *key, core::mem::replace(stubs, Box::new([])), *given);
            core.flights.reclaim(id);
            MadeRoute::Delegated { request, key, tasks: batch.numbers, stubs, given }
        }
        Some(Flight::Internal(Internal::Admission | Internal::Delegate | Internal::Repair { .. })) => {
            core.flights.reclaim(id);
            MadeRoute::Internal
        }
        Some(_) | None => MadeRoute::Internal,
    }
}

fn accept_task_proposal(token: Token, proposer: u64, proposal: u64, message: u64, by: tasks::Party) -> MadeRoute {
    MadeRoute::Tasks(Box::new(tasks::Event::DecideProposal {
        reply_to: ReplyTo::new(token),
        proposer,
        proposal,
        message: Some(message),
        by,
        decision: tasks::ProposalDecision::Accept,
    }))
}

fn save_accepted_batch(
    core: &Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    batch: MadeBatch,
    person: u64,
    proposer: u64,
    proposal: u64,
) {
    let MadeBatch { first, last, numbers } = batch;
    let count = match last.checked_sub(first) {
        Some(count) => count.checked_add(1),
        None => None,
    };
    assert_eq!(count, Some(len_u64(numbers.len())), "batch numbers are consecutive");
    let project = core.tasks.task(proposer).expect("accepted proposer").project;
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::ProposalDecision(
        crate::ProposalDecisionRecord {
            project,
            proposer: people::Proposer::Task(proposer),
            proposal,
            kind: tasks::ProposalKind::Batch,
            by: person,
            at: env.wall,
            choice: people::ProposalChoice::Accepted,
            created: Some((first, last)),
        },
    ))))));
}
