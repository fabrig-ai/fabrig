//! Consume host continuations and translate the outputs marked by the core.

use crate::{
    Core, CoreEvent, Limits, Output, PartKey,
    engine::{
        Peer, Request,
        host::{Assemble, Channel, Down},
    },
};
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use skein_lib::{Env, Queue, ReplyTo, Token};

/// Outputs that still need the hosts' state after the batch has been selected.
#[derive(Hash, Debug)]
pub(crate) enum HostWork {
    Assign { channel: Token, run: Token, attempt: Token },
    Refuse { channel: Token, hello: Option<fleet::HelloRefused> },
    Relay { task: u64, attempt: u64, word: jig_domain_tasks::Word },
    TaskTerminalAcknowledged { task: u64, attempt: u64 },
    TaskTurnKept { task: u64, attempt: u64, turn: u32 },
    TaskPartKept { key: PartKey },
    StopRun { task: u64, attempt: u64 },
    CallBusy { to: ReplyTo },
    PartBusy { key: PartKey },
    Send { channel: Token, down: wire::LinkDown },
    DropAssignment { task: u64 },
}

impl HostWork {
    pub(crate) fn is_now(&self) -> bool {
        match self {
            Self::CallBusy { .. } | Self::PartBusy { .. } | Self::Send { .. } | Self::DropAssignment { .. } => true,
            Self::Assign { .. }
            | Self::Refuse { .. }
            | Self::Relay { .. }
            | Self::TaskTerminalAcknowledged { .. }
            | Self::TaskTurnKept { .. }
            | Self::TaskPartKept { .. }
            | Self::StopRun { .. } => false,
        }
    }
}

/// Translate stateful host work only for outputs that survived start filtering.
/// Process it at its position in the batch, then drain immediate follow-ups.
pub(crate) fn emit(core: &mut Core, env: &Env<Limits>, batch: Queue<Output>, out: &mut Queue<Request>) {
    if batch.is_empty() {
        return;
    }
    let mut pending = Queue::uncapped();
    emit_batch(core, batch, &mut pending, out);
    for _ in 0..env.limits.routes {
        let Some(event) = pending.pop() else { break };
        let batch = crate::routing::step(core, env, event);
        emit_batch(core, batch, &mut pending, out);
    }
    assert!(pending.is_empty(), "host continuations finish in one decision");
}

fn emit_batch(core: &mut Core, mut batch: Queue<Output>, pending: &mut Queue<CoreEvent>, out: &mut Queue<Request>) {
    for _ in 0..batch.len() {
        match batch.pop().expect("core output count") {
            Output::Port(value) => out.push(value),
            Output::Host(work) => translate(core, work, pending, out),
        }
    }
}

fn translate(core: &mut Core, work: HostWork, pending: &mut Queue<CoreEvent>, out: &mut Queue<Request>) {
    let link = &mut core.hosting.port;
    let (channel, down) = match work {
        HostWork::Assign { channel, run, attempt } => {
            let down = if let Some(job) = link.jobs.get(&run.raw()) {
                assert_eq!(job.attempt, attempt.raw(), "current job assignment fence");
                Down::AssignJob(job.clone())
            } else {
                let assignment = link.runs.remove(&run.raw()).expect("placed claim has an assembled assignment");
                assert_eq!(assignment.attempt, attempt.raw(), "current run assignment fence");
                Down::Assign(assignment)
            };
            (channel, down)
        }
        HostWork::Relay { task, attempt, word } => {
            let bytes = skein_lib::length::len_u64(word.words.len());
            link.hold_counted(
                fleet::Event::Inbound { run: Token::new(task), attempt: Token::new(attempt), message: word },
                bytes,
                out,
            );
            return;
        }
        HostWork::TaskTerminalAcknowledged { task, attempt } => {
            if let Some(job) = link.jobs.get(&task)
                && job.attempt == attempt
            {
                link.jobs.remove(&task);
            }
            link.hold(fleet::Event::Acknowledge { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        HostWork::TaskTurnKept { task, attempt, turn } => {
            link.hold(fleet::Event::TurnKept { run: Token::new(task), attempt: Token::new(attempt), turn }, out);
            return;
        }
        HostWork::TaskPartKept { key } => {
            link.hold(
                fleet::Event::PartKept {
                    run: Token::new(key.task),
                    attempt: Token::new(key.attempt),
                    part: key.number,
                },
                out,
            );
            return;
        }
        HostWork::StopRun { task, attempt } => {
            link.hold(fleet::Event::Cancel { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        HostWork::Refuse { channel, hello } => {
            link.disconnect(channel);
            (channel, Down::Refuse { hello })
        }
        HostWork::CallBusy { to } => {
            super::calls::answered(core, to, None, out);
            return;
        }
        HostWork::PartBusy { key } => {
            pending.push(CoreEvent::Fleet(fleet::Event::PartBusy {
                run: Token::new(key.task),
                attempt: Token::new(key.attempt),
                part: key.number,
            }));
            return;
        }
        HostWork::Send { channel, down } => {
            if link.connected(channel) {
                out.push(Request::Now(Peer::Host(Channel(channel), Down::Link(down, None))));
            }
            return;
        }
        HostWork::DropAssignment { task } => {
            link.drop_assignment(task);
            out.push(Request::Now(Peer::Hosting(Assemble::Dropped { task })));
            return;
        }
    };
    out.push(Request::Held(Peer::Host(Channel(channel), down)));
}
