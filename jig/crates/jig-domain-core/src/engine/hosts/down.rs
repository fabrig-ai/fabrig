//! Consume host continuations and translate the outputs marked by the core.

use crate::{
    Core, Limits, Output, PartKey,
    engine::{
        Peer, Request,
        host::{Assemble, Channel, Down},
    },
    vocabulary::Work,
};
use jig_domain_contract::{Ask, Connector, procedures, resources};
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use skein_lib::{Env, Queue, ReplyTo, Set, Token};

/// Outputs that still need the hosts' state after the batch has been selected.
#[derive(Hash, Debug)]
pub(crate) enum HostWork {
    Assign { channel: Token, run: Token, attempt: Token },
    Refuse { channel: Token, hello: Option<fleet::HelloRefused> },
    Relay { task: u64, attempt: u64, word: jig_domain_tasks::Word },
    TaskTerminalAcknowledged { task: u64, attempt: u64 },
    TaskTurnKept { task: u64, attempt: u64, turn: u32 },
    TaskPartKept { key: PartKey },
    TaskOutputKept { task: u64, attempt: u64, output: u32 },
    StopRun { task: u64, attempt: u64 },
    CallBusy { to: ReplyTo },
    PartBusy { key: PartKey },
    OutputBusy { task: u64, attempt: u64, output: u32 },
    Send { channel: Token, down: wire::LinkDown },
    DropAssignment { task: u64 },
}

impl HostWork {
    pub(crate) fn is_now(&self) -> bool {
        match self {
            Self::CallBusy { .. }
            | Self::PartBusy { .. }
            | Self::OutputBusy { .. }
            | Self::Send { .. }
            | Self::DropAssignment { .. } => true,
            Self::Assign { .. }
            | Self::Refuse { .. }
            | Self::Relay { .. }
            | Self::TaskTerminalAcknowledged { .. }
            | Self::TaskTurnKept { .. }
            | Self::TaskPartKept { .. }
            | Self::TaskOutputKept { .. }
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
    let output_start = out.len();
    let mut moved = Set::with_capacity(u32::MAX);
    let mut procedures = Set::with_capacity(u32::MAX);
    let mut pending = Queue::uncapped();
    emit_batch(core, batch, &mut pending, &mut moved, &mut procedures, out);
    for _ in 0..env.limits.routes {
        let Some(work) = pending.pop() else { break };
        let batch = crate::routing::host_follow_up(core, env, work);
        emit_batch(core, batch, &mut pending, &mut moved, &mut procedures, out);
    }
    assert!(pending.is_empty(), "host continuations finish in one decision");
    finish_holder_moves(core, output_start, moved, out);
    finish_delegate_moves(core, output_start, &procedures, out);
}

fn emit_batch(
    core: &mut Core,
    mut batch: Queue<Output>,
    pending: &mut Queue<Work>,
    moved: &mut Set<(u64, u16)>,
    procedures: &mut Set<(u64, u16)>,
    out: &mut Queue<Request>,
) {
    for _ in 0..batch.len() {
        match batch.pop().expect("core output count") {
            Output::Port(Request::Ask(
                Connector(connector),
                Ask::Resources(resources::Ask::HolderMoved { task, .. }),
            )) => {
                moved.insert((task, connector)).expect("subset of this decision's connector notices");
            }
            Output::Port(Request::Ask(
                Connector(connector),
                Ask::Procedures(procedures::Ask::DelegateMoved { task, .. }),
            )) => {
                procedures.insert((task, connector)).expect("one candidate per procedure requester");
            }
            Output::Port(mut value) => {
                if let Request::Ask(_, ask) = &mut value
                    && let Some(context) = delegation_context(ask)
                {
                    context.handed_down = core.handed_down(context.task);
                }
                out.push(value);
            }
            Output::Host(work) => translate(core, work, pending, out),
        }
    }
}

fn delegation_context(ask: &mut Ask) -> Option<&mut jig_domain_contract::ops::RunContext> {
    if let Ask::Procedures(ask) = ask {
        return match ask {
            procedures::Ask::Start { context, .. }
            | procedures::Ask::Made { context }
            | procedures::Ask::Messaged { context, .. }
            | procedures::Ask::Held { context }
            | procedures::Ask::Released { context }
            | procedures::Ask::Closing { context }
            | procedures::Ask::Restored { context } => Some(context),
            procedures::Ask::StepMade { context, .. } | procedures::Ask::StepRefused { context, .. } => {
                context.as_deref_mut()
            }
            procedures::Ask::Seeded { .. }
            | procedures::Ask::PersonSeeded { .. }
            | procedures::Ask::DelegateMoved { .. }
            | procedures::Ask::Ended { .. }
            | procedures::Ask::PersonQuestionMade { .. }
            | procedures::Ask::WaitsChanged { .. }
            | procedures::Ask::WaitsRefused { .. } => None,
        };
    }
    if let Ask::Resources(
        resources::Ask::Hold { context, .. }
        | resources::Ask::HoldTaken { context, .. }
        | resources::Ask::HoldClaimed { context, .. },
    ) = ask
    {
        return Some(context);
    }
    None
}

// Several child task decisions can land in one engine decision. In particular,
// closing can settle synchronously, in which case only the release goes out.
fn finish_holder_moves(core: &Core, output_start: u32, mut moved: Set<(u64, u16)>, out: &mut Queue<Request>) {
    if moved.is_empty() {
        return;
    }
    for request in out.iter().skip(skein_lib::usize_of(output_start)) {
        if let Request::Ask(Connector(connector), Ask::Resources(resources::Ask::HoldReleased { task, .. })) = request {
            moved.remove(&(*task, *connector));
        }
    }
    for &(task, connector) in &moved {
        if let Some(mut context) = core.tasks.task_context(task) {
            context.handed_down = core.handed_down(task);
            out.push(Request::Ask(Connector(connector), Ask::Resources(resources::Ask::HolderMoved { task, context })));
        }
    }
}

// Use the final context after all sibling and host routes. Their step outcomes
// or lifecycle notices can cover a move from an earlier task-child decision.
fn finish_delegate_moves(core: &Core, output_start: u32, moved: &Set<(u64, u16)>, out: &mut Queue<Request>) {
    if moved.is_empty() || (core.start_phase().is_some() && !core.start_opened()) {
        return;
    }
    for &(task, connector) in moved {
        let Some(mut context) = core.tasks.task_context(task) else { continue };
        let mut covered = false;
        for request in out.iter().skip(skein_lib::usize_of(output_start)) {
            if let Request::Ask(Connector(owner), Ask::Procedures(ask)) = request
                && *owner == connector
            {
                covered = ask.covers_delegate_moves(&context, covered);
            }
        }
        if !covered {
            context.handed_down = core.handed_down(task);
            out.push(Request::Ask(
                Connector(connector),
                Ask::Procedures(procedures::Ask::DelegateMoved { task, context }),
            ));
        }
    }
}

fn translate(core: &mut Core, work: HostWork, pending: &mut Queue<Work>, out: &mut Queue<Request>) {
    let link = &mut core.hosting.port;
    let (channel, down) = match work {
        HostWork::Assign { channel, run, attempt } => (channel, assignment(link, run, attempt)),
        HostWork::Relay { task, attempt, word } => {
            let bytes = skein_lib::length::len_u64(word.words.len());
            super::hold_counted(
                core,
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
            super::hold(core, fleet::Event::Acknowledge { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        HostWork::TaskTurnKept { task, attempt, turn } => {
            super::hold(
                core,
                fleet::Event::TurnKept { run: Token::new(task), attempt: Token::new(attempt), turn },
                out,
            );
            return;
        }
        HostWork::TaskOutputKept { task, attempt, output } => {
            super::hold(
                core,
                fleet::Event::OutputKept { run: Token::new(task), attempt: Token::new(attempt), output },
                out,
            );
            return;
        }
        HostWork::TaskPartKept { key } => {
            super::hold(
                core,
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
            super::hold(core, fleet::Event::Cancel { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        HostWork::Refuse { channel, hello } => {
            link.disconnect(channel);
            (channel, Down::Refuse { hello })
        }
        HostWork::CallBusy { to } => {
            if let Some(work) = super::calls::answered(core, to, None, out) {
                pending.push(work);
            }
            return;
        }
        HostWork::OutputBusy { task, attempt, output } => {
            pending.push(Work::Fleet(fleet::Event::OutputBusy {
                run: Token::new(task),
                attempt: Token::new(attempt),
                output,
            }));
            return;
        }
        HostWork::PartBusy { key } => {
            pending.push(Work::Fleet(fleet::Event::PartBusy {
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

fn assignment(link: &mut super::Link, run: Token, attempt: Token) -> Down {
    if let Some(job) = link.jobs.get(&run.raw()) {
        assert_eq!(job.attempt, attempt.raw(), "current job assignment fence");
        Down::AssignJob(job.clone())
    } else {
        let assignment = link.runs.remove(&run.raw()).expect("placed claim has an assembled assignment");
        assert_eq!(assignment.attempt, attempt.raw(), "current run assignment fence");
        Down::Assign(assignment)
    }
}
