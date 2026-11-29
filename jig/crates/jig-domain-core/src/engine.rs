//! The engine passes one decision through to the core
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{Ask, Config, Core, Held, Limits, Request, Timer, start::port};
use jig_domain_contract::{Connector, Declaration, StartProblem};

use skein_lib::{Env, Queue, Time, Wall};

/// The core behind the functions a root calls.
#[derive(Hash, Debug)]
pub struct Engine {
    core: Core,
}

impl Engine {
    #[cfg(test)]
    pub(crate) fn from_core(core: Core) -> Self {
        Self { core }
    }

    /// # Errors
    /// Worker membership exceeds its bounds or the connector declarations do not hold.
    pub fn new(config: Config, connectors: &[Declaration], limits: &Limits) -> Result<Engine, StartProblem> {
        let core = Core::new(config, connectors, limits)?;
        Ok(Self { core })
    }

    /// Shared access to the core while the ports are being introduced.
    #[must_use]
    pub fn core(&self) -> &Core {
        &self.core
    }

    /// Exclusive access to the core while the ports are being introduced.
    pub fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }
}

/// Take one input as one decision, appending the core's requests in order.
pub fn step(engine: &mut Engine, env: &Env<Limits>, input: In, out: &mut Queue<Out>) {
    match input {
        In::Core(event) => {
            let requests = crate::step(&mut engine.core, env, event);
            append(requests, out);
        }
        In::Store(event) => port::store(&mut engine.core, env, event, out),
        In::Connector(connector, up) => port::connector(&mut engine.core, env, connector, up, out),
        In::Resume(resume) => port::resume(&mut engine.core, env, resume, out),
    }
}

/// Fire one due timer as one decision, appending the core's requests in order.
pub fn fire(engine: &mut Engine, env: &Env<Limits>, timer: Timer, out: &mut Queue<Out>) {
    let requests = crate::fire(&mut engine.core, env, timer);
    append(requests, out);
}

/// The core's first due timer under the root's admission.
#[must_use]
pub fn due(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Timer> {
    match admit {
        Admit::All => engine.core.due(now, wall),
        Admit::Finishing => engine.core.finishing_due(now, wall),
    }
}

/// A timer to fire when the root handles activation in a separate pass.
/// A due activation still takes precedence over every other engine timer.
#[must_use]
pub fn due_deferring_activation(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Timer> {
    engine.core.due_deferring_activation(now, wall, admit == Admit::All)
}

/// The core's earliest deadline under the root's admission.
#[must_use]
pub fn next_deadline(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Time> {
    match admit {
        Admit::All => engine.core.next_deadline(now, wall),
        Admit::Finishing => engine.core.next_finishing_deadline(now, wall),
    }
}

/// Quiescence of the core alone; the root accounts for its journal separately.
#[must_use]
pub fn idle(engine: &Engine) -> bool {
    engine.core.quiescent(true)
}

/// Append requests from a direct core entrance, keeping every output at its place.
pub fn append(mut requests: Queue<Request>, out: &mut Queue<Out>) {
    for _ in 0..requests.len() {
        let request = requests.pop().expect("core request count");
        let output = match request {
            Request::Ask { connector, ask: Ask::Connector(ask) } => Out::Ask(Connector(connector), ask),
            Request::Held(held) => match *held {
                Held::Store(load) => Out::Held(Peer::Store(load)),
                Held::Connector(connector, released) => Out::Held(Peer::Connector(connector, released)),
                Held::Acted { .. }
                | Held::Drained
                | Held::Restarting { .. }
                | Held::ApplicationDelivery { .. }
                | Held::ApplicationWatchEnded { .. }
                | Held::Read { .. }
                | Held::Applied { .. }
                | Held::CarriedUnused { .. }
                | Held::Delivery { .. }
                | Held::WatchEnded { .. }
                | Held::SettledCall { .. }
                | Held::Claimed(_)
                | Held::Assign { .. }
                | Held::ReadUsage { .. }
                | Held::ReadList { .. }
                | Held::Sources { .. }
                | Held::CheckSource { .. }
                | Held::PauseWorker { .. }
                | Held::SignOutSource { .. }
                | Held::SourceSignedOut { .. }
                | Held::Grant { .. }
                | Held::Relayed { .. }
                | Held::Inbound { .. }
                | Held::Relay { .. }
                | Held::PeopleReply { .. }
                | Held::CallAnswer { .. }
                | Held::Result { .. }
                | Held::Acknowledge { .. }
                | Held::TaskTerminalAcknowledged { .. }
                | Held::TaskPartKept { .. }
                | Held::AcknowledgePart { .. }
                | Held::PartBusy { .. }
                | Held::TaskTurnKept { .. }
                | Held::AcknowledgeTurn { .. }
                | Held::Cancel { .. }
                | Held::Refuse { .. }
                | Held::TurnBusy { .. }
                | Held::StopRun { .. }
                | Held::NotesWritten { .. }
                | Held::NotesDeleted { .. }
                | Held::PublicRead { .. }
                | Held::PublicWait { .. }
                | Held::NeedArrived { .. } => Out::Core(Request::Held(held)),
            },
            Request::Write(write) => Out::Write(write),
            other @ (Request::ProjectMade { .. } | Request::Ask { .. } | Request::Now(_)) => Out::Core(other),
        };
        out.push(output);
    }
}
