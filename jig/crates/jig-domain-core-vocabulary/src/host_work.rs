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
    /// Forget an engine-held answer that the fleet no longer needs.
    DropPayload {
        payload: Token,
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
    /// Inspect an engine-held answer after the task child refuses it.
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
}
