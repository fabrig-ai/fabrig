//! Volatile host state and the engine's half of the hosts' port.

use super::{
    Peer, Request, Resume,
    host::{Assembled, Channel, Down, In, Job},
};
use crate::{
    Assignment, Core, CoreEvent, Limits, SettledCall,
    routing::{children::unpriced_activation, flight::Flight},
};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, requests};
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Map, Queue, ReplyTo, Token};

pub(super) mod calls;
mod down;
mod incoming;

/// The host-side configuration and the port's volatile state.
#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) versions: u32,
    pub(super) port: Link,
}

impl State {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self { versions: limits.settings.versions, port: Link::new(limits) }
    }

    pub(crate) const fn transcript_bytes(&self) -> u64 {
        self.port.bytes
    }

    pub(crate) const fn pieces_dropped(&self) -> u64 {
        self.port.pieces_dropped
    }

    pub(crate) fn has_job_offer(&self, run: Token, attempt: Token) -> bool {
        if let Some(job) = self.port.jobs.get(&run.raw()) { job.attempt == attempt.raw() } else { false }
    }
}

#[derive(Hash, Debug)]
pub(super) struct Link {
    runs: Map<u64, Box<Assignment>>,
    jobs: Map<u64, Box<Job>>,
    bytes: u64,
    pieces_dropped: u64,
    channels: Map<Token, ()>,
}

#[derive(Hash, Debug)]
pub(crate) enum Continuation {
    Fleet(fleet::Event),
    Relay { to: ReplyTo, call: SettledCall },
}

impl Link {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            runs: Map::with_capacity(limits.tasks.tasks),
            jobs: Map::with_capacity(limits.tasks.tasks),
            bytes: 0,
            pieces_dropped: 0,
            channels: Map::uncapped(),
        }
    }

    fn connected(&self, channel: Token) -> bool {
        self.channels.contains_key(&channel)
    }

    fn release_bytes(&mut self, bytes: u64) {
        self.bytes = self.bytes.checked_sub(bytes).expect("released bytes were retained");
    }

    pub(super) fn drop_assignment(&mut self, task: u64) {
        self.runs.remove(&task);
        self.jobs.remove(&task);
    }

    fn disconnect(&mut self, channel: Token) {
        self.channels.remove(&channel);
    }
}

fn hold(core: &mut Core, event: fleet::Event, out: &mut Queue<Request>) {
    hold_counted(core, event, 0, out);
}

fn hold_counted(core: &mut Core, event: fleet::Event, bytes: u64, out: &mut Queue<Request>) {
    keep(core, Continuation::Fleet(event), bytes, out);
}

fn hold_answer(core: &mut Core, to: ReplyTo, call: SettledCall, out: &mut Queue<Request>) {
    let bytes = call.owned_bytes().expect("a bounded call's owned bytes");
    keep(core, Continuation::Relay { to, call }, bytes, out);
}

fn keep(core: &mut Core, continuation: Continuation, bytes: u64, out: &mut Queue<Request>) {
    let link = &mut core.hosting.port;
    link.bytes = link.bytes.checked_add(bytes).expect("held continuation bytes fit u64");
    let token = core.flights.fly(Flight::ResumeHost { continuation: Box::new(continuation), bytes });
    out.push(Request::Held(Peer::Resume(Resume(token))));
}

pub(super) fn resume(
    core: &mut Core,
    env: &Env<Limits>,
    continuation: Continuation,
    bytes: u64,
    out: &mut Queue<Request>,
) {
    core.hosting.port.release_bytes(bytes);
    match continuation {
        Continuation::Fleet(event) => super::core_event(core, env, CoreEvent::Fleet(event), out),
        Continuation::Relay { to, call } => calls::answer_call(core, env, to, Some(call), out),
    }
}

pub(super) fn input(link: &mut Link, Channel(channel): Channel, input: In) -> Option<CoreEvent> {
    let event = match input {
        In::Hello { worker, hello } => {
            link.channels.insert(channel, ()).expect("uncapped links");
            fleet::Event::Hello { channel, worker, hello }
        }
        In::Lost => {
            link.disconnect(channel);
            fleet::Event::Lost { channel }
        }
        In::Mismatch => fleet::Event::Mismatch { channel },
        In::Call(_) | In::Model { .. } | In::Ask(_) | In::Guides { .. } => {
            unreachable!("decoded inputs use their own ports")
        }
        In::Up(up) => return incoming::up(link, channel, up),
        In::Ended(ended) => incoming::ended(channel, *ended),
    };
    Some(CoreEvent::Fleet(event))
}

pub(super) fn assembled(core: &mut Core, input: Assembled) -> Option<CoreEvent> {
    let event = match input {
        Assembled::Run { assignment, workstream, kinds, version } => {
            let task = assignment.task;
            let run = Token::new(task);
            let attempt = Token::new(assignment.attempt);
            let placement = assignment.run.placement;
            let grants = assignment.grants.clone();
            core.hosting.port.runs.insert(task, assignment).expect("one assembled run per claim");
            fleet::Event::Start {
                placement: Some(placement),
                grants,
                reply_to: ReplyTo::new(run),
                run,
                attempt,
                workstream,
                assignment: fleet::Assignment { turns: run, answered: run },
                kinds,
                version,
            }
        }
        Assembled::Job(job) => {
            let task = job.task;
            let run = Token::new(task);
            let attempt = Token::new(job.attempt);
            let bound = wire::JobBound {
                kind: job.kind,
                spec: u32::try_from(job.spec.len()).expect("validated job spec"),
                result: job.result,
                deadline: job.deadline,
            };
            let workstream = job.workstream;
            let worker = core.job_worker_position(task);
            core.hosting.port.jobs.insert(task, job).expect("one assembled job per claim");
            fleet::Event::StartJob {
                reply_to: ReplyTo::new(run),
                run,
                attempt,
                workstream,
                job: bound,
                worker,
                adopt: false,
            }
        }
        Assembled::Refused { task, attempt, reason } => return refused_assembly(core, task, attempt, &reason),
    };
    Some(CoreEvent::Fleet(event))
}

fn refused_assembly(core: &mut Core, task: u64, attempt: u64, reason: &[u8]) -> Option<CoreEvent> {
    if !core.ready() || !core.current_proof(task, attempt) {
        return None;
    }
    let row = core.tasks.task(task)?;
    if tasks::run_attempt(&row.phase) != Some(attempt) || row.last_answer() == Some(attempt) {
        return None;
    }
    // The terminal record keeps the reason as well as the task's retry notice.
    let reason = Box::from(skein_lib::bytes::utf8_prefix(reason, skein_lib::usize_of(tasks::REASON_BYTES)));
    let end = tasks::End::FailedWithReason { class: tasks::Class::Permanent, reason };
    Some(CoreEvent::Tasks(unpriced_activation(core, Token::new(task), Token::new(attempt), end)))
}

/// Fence the decoded ask without retaining a call or making a decision.
pub(super) fn ask(
    core: &mut Core,
    env: &Env<Limits>,
    channel: Channel,
    ask: super::host::Ask,
    out: &mut Queue<Request>,
) {
    use super::host::Asked;
    let limits = &env.limits;

    core.start_input();
    let super::host::Ask { run, attempt, number, decoded } = ask;
    if core.start_failure().is_none() && core.fleet.owns_attempt(channel.0, run, attempt) {
        match decoded {
            Asked::Staged { connector, owner, named_tasks, workspace } => {
                if core.current_proof(run.raw(), attempt.raw())
                    && crate::request_context::fits(limits, &named_tasks)
                    && let Some(caller) = calls::caller(core, limits, run.raw())
                {
                    let named_tasks = crate::request_context::read(core, &named_tasks);
                    let workspace = if workspace {
                        match crate::routing::run::briefs::reattached(core, env, run.raw(), attempt.raw()) {
                            Some(preparation) => Some(Box::new(preparation)),
                            None => None,
                        }
                    } else {
                        None
                    };
                    out.push(Request::Ask(
                        connector,
                        Ask::Requests(requests::Ask::Asked {
                            owner,
                            channel: channel.0,
                            run,
                            attempt,
                            number,
                            caller,
                            named_tasks,
                            workspace,
                        }),
                    ));
                } else {
                    send_asked(channel, run, attempt, number, wire::AskAnswer::Refused, out);
                    out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
                }
            }
            Asked::Answered(answer) => send_asked(channel, run, attempt, number, answer, out),
        }
        return;
    }
    send_asked(channel, run, attempt, number, wire::AskAnswer::Refused, out);
    match decoded {
        Asked::Staged { connector, owner, .. } => {
            out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
        }
        Asked::Answered(_) => {}
    }
}

fn send_asked(
    channel: Channel,
    run: Token,
    attempt: Token,
    number: u64,
    answer: wire::AskAnswer,
    out: &mut Queue<Request>,
) {
    out.push(Request::Now(Peer::Host(
        channel,
        Down::Link(wire::LinkDown::Asked { run, attempt, number, answer }, None),
    )));
}

pub(crate) use down::{HostWork, emit};
