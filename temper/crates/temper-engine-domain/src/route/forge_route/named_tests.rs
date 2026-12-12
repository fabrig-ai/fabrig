//! One live artifact read at a time for a landing's named outcomes (temper/docs/design/domain/after-landing.md, 9).
use super::{CallAnswer, CallKey, Domain, Limits, ReplyTo, Token, reads};
use crate::route::host_route::{self, FlightRender};
use alloc::boxed::Box;
use skein_forge::api::{self, Commit, Read, Repository};
use temper_engine_domain_forge::test_results::Answer;
use temper_engine_domain_reporting::calls::NamedTestsFlight;

pub(in crate::route) fn start(
    domain: &mut Domain,
    limits: &Limits,
    right: Token,
    key: CallKey,
    repository: Repository,
    commit: Commit,
    tests: Box<[Box<[u8]>]>,
) {
    let flight = domain.host_calls.render(&right).expect("decoded named test read");
    // Even an answer that needs no provider read must pass repository admission.
    if let Err((layer, reason, answer)) =
        reads::admit(domain, limits, flight.project, repository, &Read::Checks { commit })
    {
        reads::refused(domain, key, layer, reason, &answer);
        host_route::read(domain, ReplyTo::new(right), *answer);
        return;
    }
    let limit = limits.forge.tiers.test_id_bytes;
    for id in &tests {
        if id.len() > skein_lib::usize_of(limit) {
            finish(domain, right, Answer::IdTooLong { limit });
            return;
        }
    }
    let Some(results) = domain.forge.named_test_sources(repository, commit, tests) else {
        finish(domain, right, Answer::NoLanding(commit));
        return;
    };
    domain.host_calls.render_mut(&right).expect("decoded named test read").render =
        FlightRender::NamedTests(Box::new(NamedTestsFlight::new(repository, results)));
    next(domain, right, key);
}

fn next(domain: &mut Domain, right: Token, key: CallKey) {
    let limits = domain.limits;
    let flight = domain.host_calls.render(&right).expect("named test read in flight");
    let FlightRender::NamedTests(tests) = &flight.render else { unreachable!("named test read in flight") };
    let remaining = tests.remaining();
    for _ in 0..=remaining {
        let flight = domain.host_calls.render_mut(&right).expect("named test read in flight");
        let FlightRender::NamedTests(tests) = &mut flight.render else { unreachable!("named test read in flight") };
        let repository = tests.repository();
        let read = tests.read(limits.forge.client.answer_bytes);
        let Some(read) = read else {
            let FlightRender::NamedTests(tests) = core::mem::replace(&mut flight.render, FlightRender::Plain) else {
                unreachable!("named test read in flight");
            };
            finish(domain, right, tests.finish());
            return;
        };
        match reads::queue_read(domain, &limits, right, key, repository, read) {
            Ok(()) => return,
            Err(error) => record(domain, right, Err(error)),
        }
    }
    unreachable!("one read or refusal per remaining entry");
}

pub(super) fn answered(domain: &mut Domain, right: Token, key: CallKey, result: Result<api::Answer, api::Error>) {
    record(domain, right, result);
    next(domain, right, key);
}

fn record(domain: &mut Domain, right: Token, result: Result<api::Answer, api::Error>) {
    let flight = domain.host_calls.render_mut(&right).expect("named test read in flight");
    let FlightRender::NamedTests(tests) = &mut flight.render else { unreachable!("named test read in flight") };
    tests.answered(result);
}

fn finish(domain: &mut Domain, right: Token, answer: Answer) {
    let flight = domain.host_calls.render(&right).expect("decoded named test read");
    let room = flight.read_room(&domain.limits);
    host_route::read(domain, ReplyTo::new(right), CallAnswer::ReadNamedTests { answer: Box::new(answer), room });
}
