//! Work the core queues for the hosts' port (`jig/docs/design/domain/engine/vocabulary.md`, 2.7).

use skein_lib::{ReplyTo, Token};

/// Immediate work queued by the core for the engine's hosts' port.
#[derive(Hash, Debug)]
pub enum HostWork {
    Send {
        channel: Token,
        down: jig_domain_link::LinkDown,
    },
    /// Answer a host call with busy.
    CallBusy {
        to: ReplyTo,
    },
}
