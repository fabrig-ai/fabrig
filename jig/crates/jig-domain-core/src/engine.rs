//! The engine routes one decision through the core and its ports
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{Ask, Config, Core, Event, Held, Limits, Request, Timer, start::port};

pub(crate) mod hosts;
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

    /// Take over host links before the first input; roots on the old path do not call this.
    pub fn use_host_port(&mut self) {
        if self.core.hosting.port.is_none() {
            self.core.hosting.port = Some(hosts::Link::new(&self.core.wait_limits));
        }
    }

    /// Live host pieces that the engine did not deliver as text or input.
    #[must_use]
    pub const fn host_pieces_dropped(&self) -> u64 {
        match &self.core.hosting.port {
            Some(port) => port.pieces_dropped(),
            None => 0,
        }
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
        In::Core(event) => core_event(engine, env, event, out),
        In::Host(channel, host::In::Receipted { receipt, .. })
            if engine.core.hosting.port.is_some() && engine.core.start_failure().is_some() =>
        {
            out.push(Out::Now(Peer::Host(channel, host::Down::Dropped { receipt })));
        }
        In::Host(channel, input) => {
            if let Some(link) = &mut engine.core.hosting.port
                && let Some(event) = hosts::input(link, channel, input, out)
            {
                core_event(engine, env, event, out);
            }
        }
        In::Hosting(input) => {
            if let Some(link) = &mut engine.core.hosting.port {
                let event = hosts::hosting(link, input);
                core_event(engine, env, event, out);
            }
        }
        In::Resume(resume) if engine.core.hosting.port.is_some() && resume.0.raw() >= hosts::RESUME_START => {
            if let Some(link) = &mut engine.core.hosting.port
                && let Some(event) = link.resume(resume.0)
            {
                core_event(engine, env, Event::Fleet(event), out);
            }
        }
        input @ (In::Store(_) | In::Connector(..) | In::Resume(_)) => {
            step_port(engine, env, input, out);
        }
    }
}

fn step_port(engine: &mut Engine, env: &Env<Limits>, input: In, out: &mut Queue<Out>) {
    let mut batch = Queue::uncapped();
    let enabled = engine.core.hosting.port.is_some();
    let port_out = if enabled { &mut batch } else { &mut *out };
    match input {
        In::Store(event) => port::store(&mut engine.core, env, event, port_out),
        In::Connector(connector, up) => port::connector(&mut engine.core, env, connector, up, port_out),
        In::Resume(resume) => port::resume(&mut engine.core, env, resume, port_out),
        In::Core(_) | In::Host(..) | In::Hosting(_) => unreachable!("not a start, store or connector port input"),
    }
    if let Some(link) = &mut engine.core.hosting.port {
        let mut pending = Queue::uncapped();
        for _ in 0..batch.len() {
            route(link, batch.pop().expect("engine port output count"), &mut pending, out);
        }
        drain(engine, env, &mut pending, out);
    }
}

fn core_event(engine: &mut Engine, env: &Env<Limits>, event: Event, out: &mut Queue<Out>) {
    let requests = crate::step(&mut engine.core, env, event);
    append(engine, env, requests, out);
}

/// Fire one due timer as one decision, appending the core's requests in order.
pub fn fire(engine: &mut Engine, env: &Env<Limits>, timer: Timer, out: &mut Queue<Out>) {
    let requests = crate::fire(&mut engine.core, env, timer);
    append(engine, env, requests, out);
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
pub fn append(engine: &mut Engine, env: &Env<Limits>, requests: Queue<Request>, out: &mut Queue<Out>) {
    if let Some(link) = &mut engine.core.hosting.port {
        let mut pending = Queue::uncapped();
        append_host_port(link, requests, &mut pending, out);
        drain(engine, env, &mut pending, out);
    } else {
        append_core(requests, out);
    }
}

fn append_host_port(
    link: &mut hosts::Link,
    mut requests: Queue<Request>,
    pending: &mut Queue<Event>,
    out: &mut Queue<Out>,
) {
    for _ in 0..requests.len() {
        route(link, output(requests.pop().expect("core request count")), pending, out);
    }
}

fn route(link: &mut hosts::Link, output: Out, events: &mut Queue<Event>, out: &mut Queue<Out>) {
    match output {
        Out::Core(Request::Held(held)) => hosts::held(link, held, out),
        Out::Core(Request::Now(now)) => hosts::now(link, now, events, out),
        other @ (Out::Core(Request::Ask { .. } | Request::ProjectMade { .. } | Request::Write(_))
        | Out::Write(_)
        | Out::Ask(..)
        | Out::Held(_)
        | Out::Now(_)) => out.push(other),
    }
}

fn drain(engine: &mut Engine, env: &Env<Limits>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    for _ in 0..env.limits.routes {
        let Some(event) = pending.pop() else { break };
        let requests = crate::step(&mut engine.core, env, event);
        let link = engine.core.hosting.port.as_mut().expect("enabled hosts' port");
        append_host_port(link, requests, pending, out);
    }
    assert!(pending.is_empty(), "host continuations finish in one decision");
}

/// Classify the core's requests inside the store, connector and start ports.
/// The engine then drains any host hand-outs from their outputs.
pub(crate) fn append_core(mut requests: Queue<Request>, out: &mut Queue<Out>) {
    for _ in 0..requests.len() {
        out.push(output(requests.pop().expect("core request count")));
    }
}

fn output(request: Request) -> Out {
    match request {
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
    }
}
