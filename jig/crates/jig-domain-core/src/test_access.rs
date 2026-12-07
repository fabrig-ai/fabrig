//! Exclusive access for kits and worlds (`jig/docs/design/domain/testing.md`, 4).
//! The gate keeps production sources from naming this module.

pub use crate::vocabulary::CoreEvent;
use crate::{
    Core, Limits,
    engine::{self, Engine, Request},
};
use alloc::boxed::Box;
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

/// Live host pieces that the engine did not deliver as text or input.
#[must_use]
pub const fn host_pieces_dropped(engine: &Engine) -> u64 {
    engine.core.hosting.pieces_dropped()
}

/// The scoped roster used by connector admission.
#[must_use]
pub fn project_roster(engine: &Engine, project: u32) -> jig_domain_contract::settings::Roster {
    crate::settings::facts::roster(core(engine), project)
}

/// Read the task's numbered models beyond its charter's named choices.
#[must_use]
pub fn beyond(core: &Core, task: u64) -> skein_lib::List<(u32, crate::Model, bool)> {
    let models = core.beyond(task);
    let mut result = skein_lib::List::with_capacity(models.len());
    for model in models.into_boxed() {
        result.push((model.number, model.model, model.withdrawn)).expect("one row per beyond model");
    }
    result
}

/// Step one core event and append its outputs in engine order.
pub fn step_core(engine: &mut Engine, env: &Env<Limits>, event: CoreEvent, out: &mut Queue<Request>) {
    engine::core_event(core_mut(engine), env, event, out);
}

/// Select a start page for a tasks world using the core's offer rules.
#[must_use]
pub fn start_messages(
    inbox: Box<[jig_domain_tasks::Word]>,
    most: u32,
    offered: jig_domain_tasks::Reasons,
) -> Box<[jig_domain_tasks::Word]> {
    crate::routing::run::preparation::start_messages(inbox, most, offered)
}

/// The instructions the run preparer takes for a standing wake.
#[must_use]
pub fn standing_run_instructions(engine: &Engine, task: u64, reasons: jig_domain_tasks::Reasons) -> Box<[u8]> {
    use crate::routing::run::parts::{project_words, run_instructions};
    let core = core(engine);
    let row = core.tasks.task(task).expect("standing task is live");
    let agent = row.agent().expect("standing task is an agent");
    run_instructions(core.charter_of(task), project_words(core, task), agent.instructions.as_deref(), reasons, true)
}
