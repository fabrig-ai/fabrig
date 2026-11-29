//! Work the core queues for the hosts' port (`jig/docs/design/domain/engine/vocabulary.md`, 2.7).

use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};

/// Immediate work queued by the core for the engine's hosts' port.
#[derive(Hash, Debug)]
pub enum HostWork {
    Send {
        channel: Token,
        down: jig_domain_link::LinkDown,
    },
    /// The host receives a read answer without waiting for a commit (domain/engine/vocabulary.md, 1.4).
    Relayed {
        channel: Token,
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        answer: Token,
    },
    /// Forget a engine-held host payload that the fleet no longer needs.
    DropPayload {
        payload: Token,
    },
    /// Read the engine-held part after the fleet admits it.
    PartPayload {
        run: Token,
        attempt: Token,
        part: u32,
        body: Token,
    },
    /// Read the engine-held turn payload before routing the charged turn.
    TurnPayload {
        run: Token,
        attempt: Token,
        turn: u32,
        body: Token,
    },
    /// Read and translate the engine-held answer payload before the task terminal.
    AnswerPayload {
        run: Token,
        attempt: Token,
        payload: Token,
        /// Answering worker's fleet position, none on the engine.
        worker: Option<u32>,
        /// Fleet restart wait at the answer's decision.
        window: skein_lib::Duration,
    },
    /// Read the engine-held transcript after the task accepts its charge.
    AcceptedTurn {
        payload: Token,
        task: u64,
        attempt: u64,
        turn: u32,
        accepted: tasks::Accepted,
    },
    /// Inspect a engine-held host payload after the task child refuses it.
    RefusedPayload {
        request: Token,
        problem: tasks::Problem,
    },
    /// Answer a host call with busy.
    CallBusy {
        to: ReplyTo,
    },
    /// A current host's call found no room; only its name crosses.
    RelayBusy {
        channel: Token,
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    /// A fenced call or an overlong name changed nothing.
    DropCall {
        call: fleet::Call,
    },
    /// The host did not take this message; its durable inbox word remains unread.
    Undelivered {
        run: Token,
        attempt: Token,
        message: fleet::Message,
    },
}
