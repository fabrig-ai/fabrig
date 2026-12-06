//! Routing `see` reads through the root (temper/docs/design/domain/agent/ask-temper.md, 1).
use super::{Decision, Delivery, Domain, Env, Limits, ReplyTo, Work, emit};
use crate::{CallAnswer, CallKey, SeePage};
use alloc::boxed::Box;
use jig_domain_core::{
    self as core,
    reads::{Answer, ApplicationFacts, Read, Reader, Standing},
};
use skein_lib::Token;
use temper_engine_domain_reporting::see::{self, ForgeStep, PersonStep, Start};
use temper_engine_domain_see::{SeeAnswer, person::Part};

pub(crate) use temper_engine_domain_reporting::calls::{Access, SeeFlight, SeeReading};
#[cfg(test)]
pub(crate) use temper_engine_domain_see::{Address, address};

pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    line: Box<[u8]>,
    from: u32,
    page: Option<SeePage>,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = domain.host_calls.render_mut(&right).expect("admitted see flight");
    let key = flight.key.expect("decoded see flight");
    let (line, answer) = match see::start(&domain.forge, domain.config.forge_connector, flight, line, from, page) {
        Start::Ways { line, project, party } => {
            let answer = match super::ways::read_document(domain, env, decision, project, party) {
                Some(document) => SeeAnswer::Ways(Box::new(document)),
                None => SeeAnswer::Unknown,
            };
            (line, answer)
        }
        Start::Core { standing, read } => return ask(domain, to, key, standing, read),
        Start::Forge { repository, read } => {
            return Domain::read_forge_call(domain, &env.limits, to, key, repository, read);
        }
        Start::Answer { line, answer } => (line, answer),
    };
    emit(decision, &env.limits, Delivery::Host(see::delivery(to, line, from, None, answer)));
}

fn ask(domain: &mut Domain, to: ReplyTo, key: CallKey, standing: Standing, read: Read) {
    domain.work.push(Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Read {
        reader: Reader::Run { to, key, standing },
        read,
    })));
}

pub(super) fn forge_answered(domain: &mut Domain, to: ReplyTo, answer: CallAnswer) {
    let right = to.into_token();
    let flight = domain.host_calls.render_mut(&right).expect("see forge flight");
    let limits = domain.limits;
    match see::forge_answer(&domain.forge, flight, ReplyTo::new(right), answer, limits.forge.client.answer_bytes) {
        ForgeStep::Read { key, repository, read } => {
            Domain::read_forge_call(domain, &limits, ReplyTo::new(right), key, repository, read);
        }
        ForgeStep::Deliver(delivery) => {
            let request = crate::boundary::delivery_output(Delivery::Host(delivery));
            assert!(super::now(domain, request), "see forge render door reserved");
        }
    }
}

pub(super) fn proposal_answered(domain: &mut Domain, to: ReplyTo, answer: core::ProposalRead) {
    let right = to.into_token();
    let flight = domain.host_calls.render(&right).expect("see proposal flight");
    let delivery = see::proposal_answer(flight, ReplyTo::new(right), answer);
    let request = crate::boundary::delivery_output(Delivery::Host(delivery));
    assert!(super::now(domain, request), "see proposal render door reserved");
}

pub(super) fn person_reading(domain: &Domain, right: Token) -> bool {
    let Some(flight) = domain.host_calls.render(&right) else { return false };
    see::person_reading(flight)
}

pub(super) fn person_answered(domain: &mut Domain, to: ReplyTo, answer: Part) {
    let right = to.into_token();
    let Some(flight) = domain.host_calls.render_mut(&right) else { return };
    match see::person_answer(flight, ReplyTo::new(right), answer) {
        PersonStep::Read { key, read } => ask(domain, ReplyTo::new(right), key, Standing::Requester, read),
        PersonStep::Names { party, project } => {
            let token = domain.fresh_part();
            let flight = domain.host_calls.render_mut(&right).expect("person read flight");
            see::naming(flight, token);
            let input = core::engine::party::In::Read {
                reader: Reader::Application { reply: ReplyTo::new(token), party },
                read: Read::Project { project },
            };
            domain.work.push(Work::Engine(core::Event::Party(input)));
        }
        PersonStep::Deliver(delivery) => deliver_person(domain, delivery),
    }
}

/// The supplemental project answer supplies names for the requester's read.
pub(super) fn person_named(domain: &mut Domain, reply: ReplyTo, answer: Answer, facts: Option<Box<ApplicationFacts>>) {
    let token = reply.into_token();
    let Some(right) = domain.host_calls.person_name_reply(token) else { return };
    let flight = domain.host_calls.render_mut(&right).expect("matched read flight");
    let delivery =
        see::person_named(&domain.forge, domain.config.forge_connector, flight, ReplyTo::new(right), answer, facts);
    deliver_person(domain, delivery);
}

fn deliver_person(domain: &mut Domain, delivery: Box<crate::HostDelivery>) {
    let request = crate::boundary::delivery_output(Delivery::Host(delivery));
    assert!(super::now(domain, request), "see person render door reserved");
}
