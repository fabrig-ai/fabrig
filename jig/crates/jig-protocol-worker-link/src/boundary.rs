//! Streams belong to the layer; the dial policy belongs here (protocol/channel/worker-link.md, 1.1).
use alloc::boxed::Box;
use jig_domain_host as host;
pub use jig_protocol_worker_wire::Loss;
use jig_protocol_worker_wire::Part;
use skein_channel::{Lower, LowerEvent};
use skein_lib::{Duration, Secret, Time, Token};
#[derive(Debug)]
pub enum Event {
    SourceFault,
    Hello { hello: jig_domain_link::Hello },
    Up { up: host::LinkUp, parts: Box<[Part]> },
    Dialled { connection: Token },
    Unreachable,
    Stop,
    Abort,
    Lower { connection: Token, event: LowerEvent },
    Gone { connection: Token },
    CancelRelay { run: Token, attempt: Token, call: Box<[u8]> },
}
/// A grant's value: a credential with its scheme, or an application's
/// secret, or a program source's name.
#[derive(Debug)]
pub enum GrantValue {
    Credential { scheme: Scheme, token: Secret },
    Application { secret: Secret },
}
/// How a credential is presented (protocol/channel/README.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    Bearer,
    Key,
}
#[derive(Debug)]
pub enum Request {
    /// Each whole engine figure record (protocol/channel/figures.md, 4).
    Figures {
        figures: jig_protocol_worker_wire::Figures,
    },
    Ready,
    /// A peer's refusal, before loss and redial.
    Refused {
        reason: u16,
        text: Box<[u8]>,
    },
    RelayCancelled {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    ResendPart {
        run: Token,
        attempt: Token,
        part: u32,
    },
    /// The link's backoff for an `output busy` fired: send that record again.
    ResendOutput {
        run: Token,
        attempt: Token,
        output: u32,
    },
    Resend {
        run: Token,
        attempt: Token,
        turn: u32,
    },
    Lost,
    GracePassed,
    /// Each restart word, kept with its channel (protocol/channel/restart.md, 4).
    Restarting {
        wait: Duration,
    },
    Closed,
    Down {
        down: host::LinkDown,
        parts: Box<[Part]>,
    },
    Value {
        account: u32,
        generation: u64,
        expires: Time,
        value: GrantValue,
    },
    Dial,
    Lower {
        connection: Token,
        lower: Lower,
    },
    Close {
        connection: Token,
    },
    Abort {
        connection: Token,
    },
    /// A content-free loss, including the refusal's operator reason.
    Fact {
        why: Loss,
    },
}
