//! The root's pass-through to jig's engine (jig/docs/design/domain/engine/vocabulary.md, 2).

use crate::limits::{Limits, environment_core};
use jig_domain_core::{self as core, Engine, Timer};
use skein_lib::{Env, Queue};

pub(crate) use temper_engine_domain_settings::startup::{Status, status};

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
