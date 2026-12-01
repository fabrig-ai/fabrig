//! Connector-owned keyed requests and their synchronous party parts
//! (`domain/connectors-facts.md`, section 1.5; `domain/model.md`, section 5).
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).

use crate::engine::{Peer, Request};
use crate::{
    Carrying, Core, Family, Limits, Output, fresh,
    routing::{
        Work,
        party::dispatch::{Party, Routed},
    },
};
use alloc::boxed::Box;
use contract::{
    ops::{Act, Actor, Op},
    requests::{PartyFacts, PartyKind},
};
use jig_domain_contract as contract;
use jig_domain_people as people;
use skein_lib::{Env, Map, Queue, Token};

type Keys = Map<(u64, [u8; 16]), [u8; 32]>;

/// The application's keyed requests (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Application {
    keys: Map<u16, Keys>,
    input: Option<Input>,
}

impl Application {
    pub(crate) fn new(declarations: &[contract::Declaration], bound: u32) -> Self {
        let mut keys = Map::with_capacity(bound);
        for declaration in declarations {
            if declaration.held_keys > 0 {
                keys.insert(declaration.connector.0, Map::with_capacity(declaration.held_keys))
                    .expect("bounded connector declarations");
            }
        }
        Self { keys, input: None }
    }

    pub(crate) fn hold_key(&mut self, connector: u16, party: u64, key: [u8; 16], digest: [u8; 32]) {
        let keys = self.keys.get_mut(&connector).expect("connector declares held keys");
        let previous = keys.insert((party, key), digest).expect("connector's declared held-key bound");
        assert!(previous.is_none() || previous == Some(digest), "a held key keeps its digest");
    }

    pub(crate) fn free_key(&mut self, connector: u16, party: u64, key: [u8; 16]) {
        if let Some(keys) = self.keys.get_mut(&connector) {
            let _removed = keys.remove(&(party, key));
        }
    }

    pub(super) fn key_conflicts(
        &self,
        people: &people::Domain,
        env: &Env<Limits>,
        act: &Act,
        carrying: Option<&Carrying>,
    ) -> bool {
        let Actor::Party { sign_in, key, .. } = act.by else { return false };
        for (number, keys) in &self.keys {
            if keys.is_empty() {
                continue;
            }
            let Some(party) = people.person(sign_in, env.now, env.wall) else { return false };
            let Some(held) = keys.get(&(party, key)) else { continue };
            if !act.compound
                && let Some(Carrying::Application { .. }) = carrying
                && let [Op::Application { connector, digest }] = act.ops.as_slice()
                && (connector, digest) == (number, held)
            {
                continue;
            }
            return true;
        }
        false
    }

    fn hold_input(&mut self, input: Input) {
        assert!(self.input.is_none(), "one admission at a time");
        self.input = Some(input);
    }

    fn take_input(&mut self) -> Option<Input> {
        self.input.take()
    }

    #[cfg(test)]
    pub(crate) const fn input_pending(&self) -> bool {
        self.input.is_some()
    }
}

#[derive(Hash, Debug)]
pub(crate) struct Flight {
    pub connector: u16,
    pub token: Token,
    pub part: Option<bool>,
    pub person: u64,
    pub sign_in: u64,
    pub scope: people::ApplicationScope,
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
    pub sign_in: u64,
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
        if core.config.connectors().contains(&input.connector) {
            out.push(Output::Port(Request::Ask(
                contract::Connector(input.connector),
                contract::Ask::Requests(contract::requests::Ask::Drop { owner: input.owner }),
            )));
        }
        return first(input.carried, out);
    }
    let Input { connector, owner, .. } = input;
    core.application.hold_input(input);
    let routed = super::party::people::route_people(core, env, work, people::Event::Act { act, models });
    // Still here only when people did not admit it: refused, answered
    // from a retained answer, or joined to the flight of its key.
    let unused = match core.application.take_input() {
        Some(input) => input.carried,
        None => None,
    };
    let mut out = first(unused, routed);
    if core.config.connectors().contains(&connector) {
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

    let input = core.application.take_input();
    let carried = match &input {
        Some(input) => input.carried,
        None => None,
    };
    let (owner, sign_in, named_tasks) = match input {
        Some(input) if input.connector == connector && core.config.connectors().contains(&connector) => {
            (input.owner, input.sign_in, input.named_tasks)
        }
        Some(_) | None => {
            if let Some(number) = carried {
                routed.out.push(unused(number));
            }
            routed.work.push(Work::People(people::Event::Decided {
                request,
                outcome: people::Outcome::refused(people::Refusal::NotOffered),
            }));
            return;
        }
    };
    let Some(number) = fresh(&mut core.counters, Family::Application) else {
        if let Some(number) = carried {
            routed.out.push(unused(number));
        }
        routed.work.push(Work::People(people::Event::Decided {
            request,
            outcome: people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic }),
        }));
        return;
    };
    let token = Token::new(number);
    let facts = party_facts(core, person, scope, env.limits.tasks.tree_tasks);
    let named_tasks = crate::request_context::read(core, &named_tasks);
    let request = core.flights.fly(super::flight::Flight::Application {
        request,
        route: Flight { connector, token, part: None, person, sign_in, scope, carried },
    });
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

pub(crate) fn continued(
    core: &mut Core,
    env: &Env<Limits>,
    source: u16,
    request: Token,
    named: &[u64],
) -> Queue<Output> {
    let Some((_, flight)) = core.flights.application_mut(request) else { return empty() };
    if flight.connector != source {
        return empty();
    }
    let (person, sign_in, scope) = (flight.person, flight.sign_in, flight.scope);
    let (facts, named_tasks): (_, Box<[_]>) = if core.people.person(sign_in, env.now, env.wall) == Some(person)
        && crate::request_context::fits(&env.limits, named)
    {
        (Some(party_facts(core, person, scope, env.limits.tasks.tree_tasks)), crate::request_context::read(core, named))
    } else {
        (None, Box::new([]))
    };
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Ask(
        contract::Connector(source),
        contract::Ask::Requests(contract::requests::Ask::Continued { request, facts, named_tasks }),
    )));
    out
}

pub(crate) fn part(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    intent: people::PartyIntent,
) -> Queue<Output> {
    let Some((original, flight)) = core.flights.application_mut(request) else { return empty() };
    assert!(flight.part.is_none(), "one synchronous core part at a time");
    let connector = flight.connector;
    let (person, sign_in) = (flight.person, flight.sign_in);
    if core.people.person(sign_in, env.now, env.wall) != Some(person) {
        return answer(connector, request, people::Outcome::Again(people::Again::Busy), false);
    }
    let original = core.flights.people_request(original).expect("application party route");
    let closed = match intent.single() {
        Some(Op::Cancel { task, .. }) => match core.tasks.task(*task) {
            None => true,
            Some(row) => match row.phase {
                crate::tasks::Phase::Closing(_) | crate::tasks::Phase::Ended(_) => true,
                crate::tasks::Phase::Waiting | crate::tasks::Phase::Active(_) | crate::tasks::Phase::Held { .. } => {
                    false
                }
            },
        },
        Some(_) | None => false,
    };
    let admitted = people::application_part(&mut core.people, &env.with(env.limits.people), original, intent);
    match admitted {
        Ok(route) => {
            core.flights.application_mut(request).expect("application part owner").1.part = Some(closed);
            let mut child = Queue::uncapped();
            child.push(route);
            super::party::people::tag_people_part(core, env, child, work, Some((request, original, connector)))
        }
        Err(outcome) => answer(connector, request, outcome, closed),
    }
}

pub(crate) fn answer(connector: u16, request: Token, outcome: people::Outcome, closed: bool) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Requests(contract::requests::Ask::PartAnswered { request, outcome, closed }),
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
    let Some((request, flight)) = core.flights.take_application(request) else { return empty() };
    assert!(flight.part.is_none(), "core part settled before whole outcome");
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
