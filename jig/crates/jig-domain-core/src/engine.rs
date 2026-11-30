//! The engine routes one decision through the core and its ports
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{Ask, Config, Core, Event, Held, Limits, Now, Request, Timer, host_work::HostWork, start::port};

pub(crate) mod hosts;
use jig_domain_contract::{Connector, Declaration, StartProblem};
use jig_domain_fleet as fleet;

use skein_lib::{Env, Queue, Time, Wall};

/// Public-read continuations are disjoint from the start and the hosts.
pub(crate) const PUBLIC_RESUME_START: u64 = 1_u64 << 62_u32;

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

    /// Live host pieces that the engine did not deliver as text or input.
    #[must_use]
    pub const fn host_pieces_dropped(&self) -> u64 {
        self.core.hosting.port.pieces_dropped()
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
        In::Party(input) => core_event(engine, env, Event::Party(input), out),
        In::Application(input) => core_event(engine, env, Event::Application(input), out),
        In::Account(event) => core_event(engine, env, Event::Account(event), out),
        In::Host(_, host::In::Ended(ended)) if engine.core.start_failure().is_some() => {
            if let Some((connector, part)) = ended.part {
                out.push(Out::Ask(
                    connector,
                    jig_domain_contract::Ask::Resources(jig_domain_contract::resources::Ask::Forget { part }),
                ));
            }
        }
        In::Host(channel, host::In::Call(call)) => hosts::calls::call(engine, env, channel, *call, out),
        In::Host(channel, host::In::Ask(ask)) => hosts::ask(&mut engine.core, channel, *ask, out),
        In::Host(channel, host::In::Guides { run, attempt, guides }) => {
            if engine.core.fleet.owns_attempt(channel.0, run, attempt) {
                let event = Event::Tasks(jig_domain_tasks::Event::RunGuides {
                    task: run.raw(),
                    attempt: attempt.raw(),
                    guides,
                });
                core_event(engine, env, event, out);
            }
        }
        In::Host(channel, input) => {
            if let Some(event) = hosts::input(&mut engine.core.hosting.port, channel, input) {
                core_event(engine, env, event, out);
            }
        }
        In::Hosting(host::Hosting::Answered { to, answer }) => {
            hosts::calls::answered(&mut engine.core, to, answer, out);
        }
        In::Hosting(host::Hosting::Rendered { to, key, call }) => {
            hosts::calls::rendered(&mut engine.core, &env.limits, to, key, call, out);
        }
        In::Hosting(host::Hosting::Assembled(input)) => {
            let event = hosts::assembled(&mut engine.core.hosting.port, input);
            core_event(engine, env, event, out);
        }
        In::Hosting(host::Hosting::Asked { channel, run, attempt, number, answer }) => {
            let event = Event::Fleet(fleet::Event::Asked { channel: channel.0, run, attempt, number, answer });
            core_event(engine, env, event, out);
        }
        In::Hosting(
            input @ (host::Hosting::Act { .. }
            | host::Hosting::Read { .. }
            | host::Hosting::Decided { .. }
            | host::Hosting::Subscribe { .. }),
        ) => {
            core_event(engine, env, Event::Hosting(input), out);
        }
        In::Resume(resume) if resume.0.raw() >= hosts::RESUME_START => {
            match engine.core.hosting.port.resume(resume.0) {
                Some(hosts::Continuation::Fleet(event)) => core_event(engine, env, Event::Fleet(event), out),
                Some(hosts::Continuation::Relay { to, call }) => {
                    hosts::calls::answered(&mut engine.core, to, Some(call), out);
                }
                None => {}
            }
        }
        In::Resume(resume) if resume.0.raw() >= PUBLIC_RESUME_START => {
            if let Some(read) = engine.core.public_resumes.take(resume) {
                core_event(engine, env, Event::PublicResume { read }, out);
            }
        }
        input @ (In::Store(_) | In::Connector(..) | In::Resume(_)) => {
            step_port(engine, env, input, out);
        }
    }
}

fn step_port(engine: &mut Engine, env: &Env<Limits>, input: In, out: &mut Queue<Out>) {
    let mut batch = Queue::uncapped();
    match input {
        In::Store(event) => port::store(&mut engine.core, env, event, &mut batch),
        In::Connector(connector, up) => port::connector(&mut engine.core, env, connector, up, &mut batch),
        In::Resume(resume) => port::resume(&mut engine.core, env, resume, &mut batch),
        In::Core(_) | In::Party(_) | In::Application(_) | In::Account(_) | In::Host(..) | In::Hosting(_) => {
            unreachable!("not a start, store or connector port input")
        }
    }
    let mut pending = Queue::uncapped();
    for _ in 0..batch.len() {
        let output = batch.pop().expect("engine port output count");
        route(&mut engine.core, output, &mut pending, out);
    }
    drain(engine, env, &mut pending, out);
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
    let mut pending = Queue::uncapped();
    append_host_port(&mut engine.core, requests, &mut pending, out);
    drain(engine, env, &mut pending, out);
}

fn append_host_port(core: &mut Core, mut requests: Queue<Request>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    for _ in 0..requests.len() {
        route(core, output(requests.pop().expect("core request count")), pending, out);
    }
}

fn route(core: &mut Core, output: Out, events: &mut Queue<Event>, out: &mut Queue<Out>) {
    match output {
        Out::Core(Request::Held(held)) => hosts::held(&mut core.hosting.port, held, out),
        Out::Core(Request::Now(now)) => {
            if let Now::Host(HostWork::CallBusy { to }) = *now {
                hosts::calls::answered(core, to, None, out);
            } else {
                hosts::now(&mut core.hosting.port, now, events, out);
            }
        }
        Out::Now(Peer::Hosting(host::Assemble::Dropped { task })) => {
            core.hosting.port.drop_assignment(task);
            out.push(Out::Now(Peer::Hosting(host::Assemble::Dropped { task })));
        }
        other @ (Out::Core(Request::Ask { .. } | Request::Write(_))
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
        append_host_port(&mut engine.core, requests, pending, out);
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
            Held::Hosting(value) => Out::Held(Peer::Hosting(value)),
            Held::Party(value) => Out::Held(Peer::Party(value)),
            Held::Resume(value) => Out::Held(Peer::Resume(value)),
            Held::Store(load) => Out::Held(Peer::Store(load)),
            Held::Connector(connector, released) => Out::Held(Peer::Connector(connector, released)),
            Held::Application(value) => Out::Held(Peer::Application(value)),
            Held::Assign { .. }
            | Held::ReadUsage { .. }
            | Held::ReadList { .. }
            | Held::Sources { .. }
            | Held::CheckSource { .. }
            | Held::PauseWorker { .. }
            | Held::SignOutSource { .. }
            | Held::Grant { .. }
            | Held::Inbound { .. }
            | Held::Relay { .. }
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
            | Held::StopRun { .. } => Out::Core(Request::Held(held)),
        },
        Request::Write(write) => Out::Write(write),
        Request::Now(now) => match *now {
            Now::Party(value) => Out::Now(Peer::Party(value)),
            Now::Application(value) => Out::Now(Peer::Application(value)),
            Now::Account(request) => Out::Now(Peer::Account(request)),
            Now::Hosting(value) => Out::Now(Peer::Hosting(value)),
            Now::Host(_) | Now::PartBusy { .. } => Out::Core(Request::Now(now)),
        },
    }
}
