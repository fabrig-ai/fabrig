//! The engine routes one decision through the core and its ports
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{Ask, Config, Core, Event, Held, Limits, Now, Request, Timer, host_work::HostWork, start::port};

pub(crate) mod hosts;
use alloc::boxed::Box;
use jig_domain_contract::{
    self as contract, Connector, Declaration, StartProblem, Up, lifecycle, procedures, requests,
};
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
#[expect(clippy::too_many_lines, reason = "the port dispatcher keeps early refusals beside the admitted inputs")]
pub fn step(engine: &mut Engine, env: &Env<Limits>, input: In, out: &mut Queue<Out>) {
    use crate::reads::{Read, Reader, settings};
    match input {
        // These scoped reads serve application views. They do not advance any
        // of the work that the ordinary party decision entrance advances.
        In::Party(party::In::Read {
            reader: Reader::Party { reply, sign_in },
            read: Read::RevisionMetadata { project, number },
        }) => {
            let requests = settings::revision_metadata(&mut engine.core, env, reply, sign_in, project, number);
            append_to_core(&mut engine.core, env, requests, out);
        }
        In::Party(party::In::Read {
            reader: Reader::Party { reply, sign_in },
            read: Read::ProjectProposal { project, proposer, number },
        }) => {
            let requests = settings::project_proposal(&mut engine.core, env, reply, sign_in, project, proposer, number);
            append_to_core(&mut engine.core, env, requests, out);
        }
        In::Party(input) => {
            let judged = match &engine.core.charter_room {
                Some(room) => room.settings(&engine.core.current, input),
                None => Ok(input),
            };
            match judged {
                Ok(input) => core_event(engine, env, Event::Party(input), out),
                Err((to, at, setting, failure)) => {
                    let why = jig_domain_people::Refusal::Judged { at, setting, why: failure.words() };
                    out.push(Out::Held(Peer::Party(party::Out::Reply {
                        to,
                        reply: jig_domain_people::Reply::Refused(why),
                    })));
                }
            }
        }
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
        // The connector keeps the reply right. This exchange records only the core part.
        In::Hosting(host::Hosting::ConnectorDecided { connector, key, part }) => {
            let core = &mut engine.core;
            if core.decide_named_call(key, part) {
                out.push(Out::Ask(connector, contract::Ask::Requests(requests::Ask::Kept { key })));
                let record = core.call_record(key).expect("kept named call has a record");
                out.push(Out::Write(store::Write::Save(crate::Record::Core(crate::CoreRecord::Call(record)))));
            }
        }
        In::Hosting(host::Hosting::Assembled(input)) => {
            let event = hosts::assembled(&mut engine.core.hosting.port, input);
            core_event(engine, env, event, out);
        }
        In::Hosting(host::Hosting::Asked { channel, run, attempt, number, answer }) => {
            let event = Event::Fleet(fleet::Event::Asked { channel: channel.0, run, attempt, number, answer });
            core_event(engine, env, event, out);
        }
        // A description for a retired run does not enter a decision. A
        // reserved application call still owns its completion and can drain.
        In::Hosting(host::Hosting::Subscribe { key, .. }) if !engine.core.current_proof(key.task, key.attempt) => {}
        In::Hosting(host::Hosting::Decided { key, .. })
            if !engine.core.current_proof(key.task, key.attempt)
                && engine.core.pending_calls.get(&key) != Some(&crate::CallHolder::Application) => {}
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
        // These exchanges answer before the caller continues; they advance no other work.
        In::Connector(connector, Up::Requests(requests::Up::Reserve { request, key })) => {
            let reserved = engine.core.reserve_connector_call(key);
            out.push(Out::Ask(connector, contract::Ask::Requests(requests::Ask::Reserved { request, reserved })));
        }
        In::Connector(connector, Up::Lifecycle(lifecycle::Up::Adopt { request, project, provider, parties })) => {
            let outcome = engine.core.connector_adopt_parties(&env.limits.people, project, provider, parties);
            out.push(Out::Ask(connector, contract::Ask::Lifecycle(lifecycle::Ask::Adopted { request, outcome })));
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
        // Taking a seed only allocates its number and the reply rights of any
        // funding opens. It must not advance other work before the connector uses it.
        In::Connector(connector, Up::Procedures(procedures::Up::Seed { request, ask })) => {
            use procedures::SeedAsk;
            let core = &mut engine.core;
            let seed = match ask {
                SeedAsk::Repair { project } => core.repair_seed(project),
                SeedAsk::Procedure { project } => core.procedure_seed(project),
                SeedAsk::RepairOrProcedure { project } => match core.repair_seed(project) {
                    Some(seed) => Some(seed),
                    None => core.procedure_seed(project),
                },
                SeedAsk::Pool { project, person } => core.pool_seed(project, person),
            };
            let seed = match seed {
                Some(seed) => Some(Box::new(seed)),
                None => None,
            };
            let ask = procedures::Ask::Seeded { request, seed };
            out.push(Out::Ask(connector, jig_domain_contract::Ask::Procedures(ask)));
            return;
        }
        In::Connector(connector, Up::Procedures(procedures::Up::SeedPerson { request, person })) => {
            let seed = engine.core.person_seed(person);
            let seed = match seed {
                Some(seed) => Some(Box::new(seed)),
                None => None,
            };
            let ask = procedures::Ask::PersonSeeded { request, seed };
            out.push(Out::Ask(connector, jig_domain_contract::Ask::Procedures(ask)));
            return;
        }
        In::Connector(connector, up) => port::connector(&mut engine.core, env, connector, up, &mut batch),
        In::Resume(resume) => port::resume(&mut engine.core, env, resume, &mut batch),
        In::Party(_) | In::Application(_) | In::Account(_) | In::Host(..) | In::Hosting(_) => {
            unreachable!("not a start, store or connector port input")
        }
    }
    append(engine, env, batch, out);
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

/// Append the decision's finishing outputs after its synchronous hand-offs.
pub fn finish(engine: &mut Engine, env: &Env<Limits>, out: &mut Queue<Out>) {
    let requests = crate::finish_decision(&mut engine.core, env);
    append(engine, env, requests, out);
}

/// Append the deployment header as the last write of a writing decision.
pub fn seal(engine: &mut Engine, wrote: bool, out: &mut Queue<Out>) {
    if let Some(header) = engine.core.decision_header(wrote) {
        out.push(Out::Write(store::Write::Save(header)));
    }
}

/// Reclaim retired slots at the iteration boundary.
pub fn reclaim(engine: &mut Engine) {
    engine.core.reclaim();
}

/// The first due timer under the root's admission, with owed work last.
#[must_use]
pub fn due(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Timer> {
    let timer = match admit {
        Admit::All => engine.core.due(now, wall),
        Admit::Finishing => engine.core.finishing_due(now, wall),
    };
    if timer.is_none() && !engine.core.stopping() && !idle(engine) { Some(Timer::Advance) } else { timer }
}

/// A child timer to fire when the root handles activation and advance in a separate pass.
/// A due activation still takes precedence over every other engine timer.
#[must_use]
pub fn due_deferring_activation(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Timer> {
    engine.core.due_deferring_activation(now, wall, admit == Admit::All)
}

/// The earliest deadline under the root's admission, including owed work now.
#[must_use]
pub fn next_deadline(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Time> {
    let deadline = match admit {
        Admit::All => engine.core.next_deadline(now, wall),
        Admit::Finishing => engine.core.next_finishing_deadline(now, wall),
    };
    if !engine.core.stopping() && !idle(engine) { Some(deadline.unwrap_or(now).min(now)) } else { deadline }
}

/// Whether the engine has no finishing or resumption to do now. The root
/// accounts for its journal, its own work and due timers separately.
#[must_use]
pub fn idle(engine: &Engine) -> bool {
    let core = &engine.core;
    !(core.finish_owed()
        || !core.stopping()
            && (core.fleet.ready_to_resume(!core.settling()) || crate::admission::deletion::ready(core)))
}

/// Append requests from a direct core entrance, keeping every output at its place.
pub fn append(engine: &mut Engine, env: &Env<Limits>, requests: Queue<Request>, out: &mut Queue<Out>) {
    append_to_core(&mut engine.core, env, requests, out);
}

pub(crate) fn append_to_core(core: &mut Core, env: &Env<Limits>, requests: Queue<Request>, out: &mut Queue<Out>) {
    let mut pending = Queue::uncapped();
    append_host_port(core, requests, &mut pending, out);
    drain(core, env, &mut pending, out);
}

fn append_host_port(core: &mut Core, mut requests: Queue<Request>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    for _ in 0..requests.len() {
        route(core, requests.pop().expect("core request count"), pending, out);
    }
}

fn route(core: &mut Core, request: Request, events: &mut Queue<Event>, out: &mut Queue<Out>) {
    match request {
        Request::Ask { connector, ask: Ask::Connector(ask) } => out.push(Out::Ask(Connector(connector), ask)),
        Request::Write(write) => out.push(Out::Write(write)),
        Request::Held(held) => match *held {
            Held::Hosting(value) => out.push(Out::Held(Peer::Hosting(value))),
            Held::Party(value) => out.push(Out::Held(Peer::Party(value))),
            Held::Resume(value) => out.push(Out::Held(Peer::Resume(value))),
            Held::Store(load) => out.push(Out::Held(Peer::Store(load))),
            Held::Connector(connector, released) => out.push(Out::Held(Peer::Connector(connector, released))),
            Held::Application(value) => out.push(Out::Held(Peer::Application(value))),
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
            | Held::StopRun { .. } => hosts::held(&mut core.hosting.port, *held, out),
        },
        Request::Now(now) => match *now {
            Now::Party(value) => out.push(Out::Now(Peer::Party(value))),
            Now::Application(value) => out.push(Out::Now(Peer::Application(value))),
            Now::Account(request) => out.push(Out::Now(Peer::Account(request))),
            Now::Hosting(value) => {
                if let host::Assemble::Dropped { task } = value {
                    core.hosting.port.drop_assignment(task);
                }
                out.push(Out::Now(Peer::Hosting(value)));
            }
            Now::Host(HostWork::CallBusy { to }) => hosts::calls::answered(core, to, None, out),
            Now::Host(_) | Now::PartBusy { .. } => hosts::now(&mut core.hosting.port, *now, events, out),
        },
    }
}

fn drain(core: &mut Core, env: &Env<Limits>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    for _ in 0..env.limits.routes {
        let Some(event) = pending.pop() else { break };
        let requests = crate::step(core, env, event);
        append_host_port(core, requests, pending, out);
    }
    assert!(pending.is_empty(), "host continuations finish in one decision");
}
