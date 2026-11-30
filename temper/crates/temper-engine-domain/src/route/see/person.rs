//! Handoffs for reads as the chat's requester (temper/docs/design/domain/routing.md, 1).
use super::{Address, Decision, Domain, Env, FlightRender, Limits, ReplyTo, SeeAnswer, SeeFlight, SeeReading, Work};
use crate::SeeNotRead;
use alloc::boxed::Box;
use jig_domain_core::{
    self as core,
    reads::{Answer, ApplicationFacts, Read, Reader},
};
use skein_lib::Token;
use temper_engine_domain_forge as forge;
use temper_engine_domain_see::person::{self, Gathered, Part, Step, next};

#[derive(Hash, Debug)]
pub(crate) struct Flight {
    gathered: Gathered,
    naming: Option<Token>,
}

#[expect(clippy::too_many_arguments, reason = "the person read carries its call and parsed address")]
pub(super) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: crate::CallKey,
    line: Box<[u8]>,
    from: u32,
    address: Address,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = domain.call_renders.get(&right).expect("admitted see flight");
    let project = flight.project.expect("caller project");
    match flight.requester.expect("caller requester") {
        jig_domain_tasks::Party::Person(_) => {}
        jig_domain_tasks::Party::Task(_) | jig_domain_tasks::Party::Deployment { .. } => {
            super::deliver(env, decision, to, line, from, SeeAnswer::NotRead(SeeNotRead::NoPerson));
            return;
        }
    }
    let gathered = Gathered::new(domain.config.forge_connector);
    let read = match next(&address, project, &gathered) {
        Step::Read(read) => read,
        Step::Deliver(_) => unreachable!("first person read"),
    };
    let right = to.into_token();
    domain.call_renders.get_mut(&right).expect("decoded see flight").render = FlightRender::Settings {
        see: Some(Box::new(SeeFlight {
            line,
            reading: SeeReading::Person(Box::new(Flight { gathered, naming: None })),
        })),
        from,
        requested: None,
        asked: None,
    };
    ask(domain, ReplyTo::new(right), key, read);
}

fn ask(domain: &mut Domain, to: ReplyTo, key: crate::CallKey, read: Read) {
    domain.work.push(Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Read {
        reader: Reader::Run { to, key, standing: core::reads::Standing::Requester },
        read,
    })));
}

pub(crate) fn is_reading(domain: &Domain, right: Token) -> bool {
    let Some(flight) = domain.call_renders.get(&right) else { return false };
    match &flight.render {
        FlightRender::Settings { see: Some(see), .. } => match see.reading {
            SeeReading::Person(_) => true,
            SeeReading::Settings | SeeReading::Head | SeeReading::File | SeeReading::Proposal => false,
        },
        FlightRender::Plain
        | FlightRender::ProjectRead
        | FlightRender::TaskRead
        | FlightRender::ForgeRead(_)
        | FlightRender::BranchFile { .. }
        | FlightRender::Settings { see: None, .. }
        | FlightRender::Amended(_)
        | FlightRender::Change(_)
        | FlightRender::PersonRoles(_)
        | FlightRender::Document(_)
        | FlightRender::Remember(_) => false,
    }
}

pub(crate) fn answered(domain: &mut Domain, to: ReplyTo, answer: Answer) {
    answered_part(domain, to, Part::Jig(answer));
}

pub(crate) fn document(domain: &mut Domain, to: ReplyTo, document: Option<forge::Document>) {
    let document = match document {
        Some(document) => Some(Box::new(document)),
        None => None,
    };
    answered_part(domain, to, Part::Forge(document));
}

fn flight_context(render: &mut FlightRender) -> (&mut SeeFlight, u32) {
    match render {
        FlightRender::Settings { see: Some(see), from, .. } => (see, *from),
        FlightRender::Plain
        | FlightRender::ProjectRead
        | FlightRender::TaskRead
        | FlightRender::ForgeRead(_)
        | FlightRender::BranchFile { .. }
        | FlightRender::Settings { see: None, .. }
        | FlightRender::Amended(_)
        | FlightRender::Change(_)
        | FlightRender::PersonRoles(_)
        | FlightRender::Document(_)
        | FlightRender::Remember(_) => unreachable!("see person context"),
    }
}

fn answered_part(domain: &mut Domain, to: ReplyTo, answer: Part) {
    let right = to.into_token();
    let Some(flight) = domain.call_renders.get_mut(&right) else { return };
    let key = flight.key.expect("decoded person read");
    let project = flight.project.expect("caller project");
    let Some(jig_domain_tasks::Party::Person(party)) = flight.requester else { unreachable!("person read requester") };
    let (see, _) = flight_context(&mut flight.render);
    let address = super::address(&see.line, project);
    let person = match &mut see.reading {
        SeeReading::Person(person) => person.as_mut(),
        SeeReading::Settings | SeeReading::Head | SeeReading::File | SeeReading::Proposal => {
            unreachable!("see person flight")
        }
    };
    person.gathered.push(&address, answer);
    match next(&address, project, &person.gathered) {
        Step::Read(read) => {
            ask(domain, ReplyTo::new(right), key, read);
        }
        Step::Deliver(Some(why)) => deliver(domain, right, SeeAnswer::NotRead(why)),
        Step::Deliver(None) => {
            let token = domain.fresh_part();
            let flight = domain.call_renders.get_mut(&right).expect("person read flight");
            let (see, _) = flight_context(&mut flight.render);
            let SeeReading::Person(person) = &mut see.reading else { unreachable!("person read context") };
            person.naming = Some(token);
            let input = core::engine::party::In::Read {
                reader: Reader::Application { reply: ReplyTo::new(token), party },
                read: Read::Project { project },
            };
            domain.work.push(Work::Engine(core::Event::Party(input)));
        }
    }
}

/// A supplemental project answer (through the requester's own read) supplies the display names.
pub(crate) fn named(domain: &mut Domain, reply: ReplyTo, answer: Answer, facts: Option<Box<ApplicationFacts>>) {
    let token = reply.into_token();
    let mut right = None;
    for (reply, flight) in &domain.call_renders {
        if let FlightRender::Settings { see: Some(see), .. } = &flight.render
            && let SeeReading::Person(person) = &see.reading
            && person.naming == Some(token)
        {
            right = Some(*reply);
            break;
        }
    }
    let Some(right) = right else { return };
    let flight = domain.call_renders.get_mut(&right).expect("matched read flight");
    let project = flight.project.expect("caller project");
    let Some(jig_domain_tasks::Party::Person(party)) = flight.requester else { unreachable!("person read requester") };
    let (see, _) = flight_context(&mut flight.render);
    let SeeReading::Person(person) = &mut see.reading else { unreachable!("person read context") };
    person.naming = None;
    let gathered = ::core::mem::replace(&mut person.gathered, Gathered::new(domain.config.forge_connector));
    let name = if let Answer::Document(document) = answer
        && let core::documents::Document::Project(row) = *document
    {
        row.name.bytes
    } else {
        Box::new([])
    };
    let names = if let Some(facts) = facts
        && let ApplicationFacts::Project(facts) = *facts
    {
        person::names(project, name, &facts.members, &facts.charters)
    } else {
        person::names(project, name, &skein_lib::List::with_capacity(0), &skein_lib::List::with_capacity(0))
    };
    let address = super::address(&see.line, project);
    let answer = person::answer(names, &domain.forge, address, party, project, gathered);
    deliver(domain, right, SeeAnswer::Person(Box::new(answer)));
}

fn deliver(domain: &mut Domain, right: Token, answer: SeeAnswer) {
    let flight = domain.call_renders.get_mut(&right).expect("see person flight");
    let (see, from) = flight_context(&mut flight.render);
    let request = crate::boundary::delivery_output(super::Delivery::Host(Box::new(crate::HostDelivery::See {
        to: ReplyTo::new(right),
        line: see.line.clone(),
        from,
        answer: Box::new(answer),
    })));
    assert!(crate::domain::now(domain, request), "see person render door reserved");
}
