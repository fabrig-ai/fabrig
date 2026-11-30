//! Connector-owned keyed requests and their synchronous party parts
//! (`domain/connectors-facts.md`, section 1.5; `domain/model.md`, section 5).
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).

use crate::engine::{Peer, Request};
use crate::{
    Core, CoreEvent, Family, Limits, Output, fresh,
    routing::{
        Work,
        party::dispatch::{Party, Routed},
    },
};
use alloc::boxed::Box;
use contract::{
    ops::{Act, Actor},
    requests::{PartyFacts, PartyKind},
};
use jig_domain_contract as contract;
use jig_domain_people as people;
use skein_lib::{Env, Queue, Token};

#[derive(Hash, Debug)]
pub(crate) struct Flight {
    pub connector: u16,
    pub token: Token,
    pub part: bool,
    /// The number of the value the request carried, unused if the
    /// connector cannot decide this time.
    pub carried: Option<u64>,
}

/// The request in admission: its connector, the owner retaining its
/// value, the number of the value it carried, and the tasks it names.
#[derive(Hash, Debug)]
pub(crate) struct Input {
    pub connector: u16,
    pub owner: Token,
    pub carried: Option<u64>,
    pub named_tasks: Box<[u64]>,
}

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    input: Input,
) -> Queue<Output> {
    let Actor::Party { sign_in, .. } = act.by else { unreachable!("party application input") };
    let closed = match act.scope {
        people::ApplicationScope::Project(project) => !core.open_project(project),
        people::ApplicationScope::Own | people::ApplicationScope::Deployment => false,
    };
    if closed && core.people.person(sign_in, env.now, env.wall).is_some() {
        let Actor::Party { reply: reply_to, .. } = act.by else { unreachable!("party application input") };
        let mut out = Queue::uncapped();
        out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply {
            to: reply_to,
            reply: people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role { held: None })),
        }))));
        if core.connectors.contains(&input.connector) {
            out.push(Output::Port(Request::Ask(
                contract::Connector(input.connector),
                contract::Ask::Requests(contract::requests::Ask::Drop { owner: input.owner }),
            )));
        }
        return first(input.carried, out);
    }
    assert!(core.application_input.is_none(), "one admission at a time");
    let Input { connector, owner, .. } = input;
    core.application_input = Some(input);
    let routed = super::party::people::route_people(core, env, work, people::Event::Act { act, models });
    // Still here only when people did not admit it: refused, answered
    // from a retained answer, or joined to the flight of its key.
    let unused = match core.application_input.take() {
        Some(input) => input.carried,
        None => None,
    };
    let mut out = first(unused, routed);
    if core.connectors.contains(&connector) {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Requests(contract::requests::Ask::Drop { owner }),
        )));
    }
    out
}

/// The number of a carried value, which is all the core keeps of it.
pub(crate) fn number(carried: Option<crate::Carried>) -> Option<u64> {
    match carried {
        Some(value) => Some(value.number),
        None => None,
    }
}

/// The output naming a carried value the core left unused.
pub(crate) fn unused(number: u64) -> Output {
    Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::CarriedUnused { number })))
}

/// Puts the carried value's unused output before every other output, so
/// the clients' component hears of it before the request's answer. The
/// remaining outputs retain their order.
pub(crate) fn first(unused: Option<u64>, requests: Queue<Output>) -> Queue<Output> {
    let Some(number) = unused else { return requests };
    let mut rest = requests;
    let mut out = Queue::uncapped();
    out.push(self::unused(number));
    for _ in 0..rest.len() {
        out.push(rest.pop().expect("route output count"));
    }
    out
}

pub(crate) fn admitted(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    connector: u16,
    scope: people::ApplicationScope,
) {
    let Party { request, person, role, .. } = party;

    let input = core.application_input.take();
    let carried = match &input {
        Some(input) => input.carried,
        None => None,
    };
    let (owner, named_tasks) = match input {
        Some(input) if input.connector == connector && core.connectors.contains(&connector) => {
            (input.owner, input.named_tasks)
        }
        Some(_) | None => {
            if let Some(number) = carried {
                routed.out.push(unused(number));
            }
            routed.work.push(Work::Event(CoreEvent::People(people::Event::Decided {
                request,
                outcome: people::Outcome::refused(people::Refusal::NotOffered),
            })));
            return;
        }
    };
    let Some(number) = fresh(&mut core.counters, Family::Application) else {
        if let Some(number) = carried {
            routed.out.push(unused(number));
        }
        routed.work.push(Work::Event(CoreEvent::People(people::Event::Decided {
            request,
            outcome: people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic }),
        })));
        return;
    };
    let token = Token::new(number);
    let facts = party_facts(core, person, scope, env.limits.tasks.tree_tasks);
    let named_tasks = crate::request_context::read(core, &named_tasks);
    let request = core
        .fly(super::flight::Flight::Application { request, route: Flight { connector, token, part: false, carried } });
    routed.out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Requests(contract::requests::Ask::Decide {
            request,
            token,
            owner,
            person,
            scope,
            role,
            facts,
            named_tasks,
            retention: env.limits.people.request_retention,
        }),
    )));
}

pub(crate) fn party_facts(core: &Core, person: u64, scope: people::ApplicationScope, tree_tasks: u32) -> PartyFacts {
    let identity = core.people.identity(person).expect("admitted party has an identity");
    let kind = match core.people.kind(person).expect("admitted party has a kind") {
        people::Kind::Person => PartyKind::Person,
        people::Kind::Service => PartyKind::Service,
    };
    let (creating_offer, roster) = match scope {
        contract::requests::ApplicationScope::Project(project) => (
            Some(Box::new(core.creating_offer(project, person, tree_tasks))),
            Some(crate::settings::facts::roster(core, project)),
        ),
        contract::requests::ApplicationScope::Own | contract::requests::ApplicationScope::Deployment => (None, None),
    };
    PartyFacts {
        project_roles: core.people.project_roles(person).expect("known party").into_boxed(),
        creating_offer,
        roster,
        login: identity.login.clone(),
        kind,
        deployment_role: core.people.role(person, people::DEPLOYMENT),
    }
}

pub(crate) fn part(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    intent: people::PartyIntent,
) -> Queue<Output> {
    let Some((original, flight)) = core.application_mut(request) else { return empty() };
    assert!(!flight.part, "one synchronous core part at a time");
    let connector = flight.connector;
    let original = core.people_request(original).expect("application party route");
    let admitted = people::application_part(&mut core.people, &env.with(env.limits.people), original, intent);
    match admitted {
        Ok(route) => {
            core.application_mut(request).expect("application part owner").1.part = true;
            let mut child = Queue::uncapped();
            child.push(route);
            super::party::people::tag_people_part(core, env, child, work, Some((request, original, connector)))
        }
        Err(outcome) => answer(connector, request, outcome),
    }
}

pub(crate) fn answer(connector: u16, request: Token, outcome: people::Outcome) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Requests(contract::requests::Ask::PartAnswered { request, outcome }),
    )));
    out
}

pub(crate) fn finished(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    outcome: Result<Token, people::Again>,
) -> Queue<Output> {
    let Some((request, flight)) = core.take_application(request) else { return empty() };
    assert!(!flight.part, "core part settled before whole outcome");
    let (outcome, unused) = match outcome {
        Ok(token) => {
            assert!(token == flight.token, "the owner kept the allocated token");
            (people::Outcome::Applied { connector: flight.connector, token }, None)
        }
        Err(why) => (people::Outcome::Again(why), flight.carried),
    };
    first(unused, super::party::people::route_people(core, env, work, people::Event::Decided { request, outcome }))
}

fn empty() -> Queue<Output> {
    Queue::uncapped()
}
