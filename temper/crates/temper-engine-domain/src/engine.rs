//! The root's pass-through to jig's engine (jig/docs/design/domain/engine/vocabulary.md, 2).

use crate::limits::{Limits, environment_core};
use jig_domain_core::{
    self as core, Engine, Timer,
    engine::{Peer, application},
};
use skein_lib::{Env, Queue, Token};

/// Last answer to the root's read-only application exchange.
#[derive(Hash, Debug)]
pub(crate) struct Status {
    pub(crate) deployment: crate::Deployment,
    pub(crate) transcript_bytes: u64,
    pub(crate) header_pending: bool,
}

pub(crate) fn status(engine: &mut Engine, env: &Env<Limits>) -> Status {
    // This exchange is synchronous and owns no request number outside this call.
    const REQUEST: Token = Token::new(0);
    let mut out = step(engine, env, core::Event::Application(application::In::Status { request: REQUEST }));
    let Some(core::Request::Now(Peer::Application(application::Out::Status {
        request: REQUEST,
        deployment,
        transcript_bytes,
        header_pending,
    }))) = out.pop()
    else {
        unreachable!("status answers its request immediately");
    };
    assert!(out.is_empty(), "status advances no work");
    Status { deployment: *deployment, transcript_bytes, header_pending }
}

pub(crate) fn step(engine: &mut Engine, env: &Env<Limits>, input: core::Event) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    core::step(engine, &environment_core(env), input, &mut out);
    out
}

pub(crate) fn fire(engine: &mut Engine, env: &Env<Limits>, timer: Timer) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    core::fire(engine, &environment_core(env), timer, &mut out);
    out
}
