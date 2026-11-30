//! Drive a core-owned event through the same decision as a port input.

pub use jig_domain_core::Event as CoreEvent;
use jig_domain_core::engine::{self, Engine, Out};
use skein_lib::{Env, Queue};

pub(crate) fn step_core_for_test(
    engine: &mut Engine,
    env: &Env<jig_domain_core::Limits>,
    event: CoreEvent,
    out: &mut Queue<Out>,
) {
    let requests = jig_domain_core::step(engine.core_mut(), env, event);
    engine::append(engine, env, requests, out);
}
