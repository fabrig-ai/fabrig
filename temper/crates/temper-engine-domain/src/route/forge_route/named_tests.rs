//! One live artifact read at a time for a landing's named outcomes.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::host_route::Flight;
    use crate::tests::{owned_repository, resume_fixture};
    use crate::{Delivery, HostDelivery, Request, WorkerRequest};
    use skein_lib::{Env, Queue, Time, Wall};
    use temper_engine_domain_forge as forge;

    #[test]
    fn named_outcomes_refuse_test_ids_past_the_configured_byte_limit() {
        const LIMIT: u32 = 5; // The UTF-8 bytes in "café"; adding "s" goes one byte over.
        const NOT_LOGGED: Commit = [0x93; 32];
        const RIGHT: Token = Token::new(1);
        const KEY: CallKey = CallKey { task: 1, attempt: 1, completion: 1, position: 1 };

        let mut limits = resume_fixture::limits();
        limits.forge.tiers.test_id_bytes = LIMIT;
        limits.authority.segments = 4; // The fixture's forge/host/owner/repository read name.
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut domain = Domain::new(resume_fixture::config(7), &limits).unwrap();
        let adopted = owned_repository(1);
        let (repository, project) = (adopted.provider, adopted.project);
        domain.forge.restore_begin(env.wall);
        forge::step(
            &mut domain.forge,
            &env.with(limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(adopted) },
            &mut Queue::uncapped(),
        );

        let rows = [("café", Answer::NoLanding(NOT_LOGGED)), ("cafés", Answer::IdTooLong { limit: LIMIT })];
        for (id, expected) in rows {
            let mut flight =
                Flight::new(KEY, b"call".as_slice().into(), b"read_ci".as_slice().into(), FlightRender::Plain);
            flight.project = Some(project);
            domain.host_calls.begin_render(RIGHT, flight).unwrap();
            let tests = Box::new([b"unit".as_slice().into(), id.as_bytes().into()]);
            start(&mut domain, &limits, RIGHT, KEY, repository, NOT_LOGGED, tests);

            let mut out = Queue::uncapped();
            crate::release(&mut domain, &env, &mut out);
            let mut observed = None;
            while let Some(request) = out.pop() {
                if let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = request
                    && let HostDelivery::Render { answer: CallAnswer::ReadNamedTests { answer, .. }, .. } = *host
                {
                    observed = Some(*answer);
                }
            }
            assert_eq!(observed, Some(expected), "{id}: named outcomes should answer without an artifact read");
            domain.host_calls.take_render(&RIGHT);
        }
    }
}
