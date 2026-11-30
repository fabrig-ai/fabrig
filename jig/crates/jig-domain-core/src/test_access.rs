//! Exclusive access for kits and worlds, as in `jig/docs/design/domain/testing.md`, 4.

pub use crate::vocabulary::Event;
use crate::{
    Core, Limits,
    engine::{self, Engine, Out},
};
use skein_lib::{Env, Queue};

/// Set up core state that cannot yet be prepared through a port.
pub fn core_mut(engine: &mut Engine) -> &mut Core {
    &mut engine.core
}

/// Step one core event and append its outputs in engine order.
pub fn step_core(engine: &mut Engine, env: &Env<Limits>, event: Event, out: &mut Queue<Out>) {
    engine::core_event(core_mut(engine), env, event, out);
}
