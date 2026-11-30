//! Exclusive access for kits and worlds, as in `jig/docs/design/domain/testing.md`, 4.

pub use crate::vocabulary::CoreEvent;
use crate::{
    Core, Limits,
    engine::{self, Engine, Request},
};
use skein_lib::{Env, Queue};

/// Read core or child state that is not available through a port.
#[must_use]
pub fn core(engine: &Engine) -> &Core {
    &engine.core
}

/// Set up core state that cannot yet be prepared through a port.
pub fn core_mut(engine: &mut Engine) -> &mut Core {
    &mut engine.core
}

/// Step one core event and append its outputs in engine order.
pub fn step_core(engine: &mut Engine, env: &Env<Limits>, event: CoreEvent, out: &mut Queue<Request>) {
    engine::core_event(core_mut(engine), env, event, out);
}
