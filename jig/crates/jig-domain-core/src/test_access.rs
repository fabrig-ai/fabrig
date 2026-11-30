//! Exclusive access for kits and worlds, as in `jig/docs/design/domain/testing.md`, 4.

use crate::{
    Core, Event, Limits,
    engine::{self, Engine, Out},
};
use skein_lib::{Env, Queue};

/// Set up core state that cannot yet be prepared through a port.
pub fn core_mut(engine: &mut Engine) -> &mut Core {
    engine.core_mut()
}

/// Step one core event and append its outputs in engine order.
pub fn step_core(engine: &mut Engine, env: &Env<Limits>, event: Event, out: &mut Queue<Out>) {
    let core = core_mut(engine);
    let requests = crate::step(core, env, event);
    engine::append_to_core(core, env, requests, out);
}
