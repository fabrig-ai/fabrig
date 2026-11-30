//! Direct core entrances for fixtures of the testing application.

pub use jig_domain_core::Event as CoreEvent;
use jig_domain_core::engine::{self, Engine, Out};
use skein_lib::{Env, Queue};

/// Step a core-owned event and append its port outputs to the test decision.
pub fn step_core_for_test(
    engine: &mut Engine,
    env: &Env<jig_domain_core::Limits>,
    event: CoreEvent,
    out: &mut Queue<Out>,
) {
    let requests = jig_domain_core::step(engine.core_mut(), env, event);
    engine::append(engine, env, requests, out);
}

pub(crate) fn is_notes_answer(event: &CoreEvent) -> bool {
    if let CoreEvent::Notes(_) = event { !event.new_work() } else { false }
}

#[cfg(test)]
pub(crate) fn route_requests_for_test(
    domain: &mut crate::Domain,
    env: &Env<crate::Limits>,
    decision: &mut skein_lib::Decision<crate::Write, crate::Delivery>,
    requests: Queue<jig_domain_core::Request>,
    work: &mut Queue<crate::Work>,
) {
    let mut out = Queue::with_capacity(requests.len());
    engine::append(&mut domain.engine, &env.with(env.limits.core), requests, &mut out);
    crate::routes::route_engine(domain, decision, out, work);
}
