//! The root wraps its children's vocabulary. Replace the connector arms when
//! copying this application; keep Store and Released (domain/root.md, 2–4).
use crate::Write;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, host::Channel};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Duration, Queue, ReplyTo, Token, Wall};

/// The store’s answer to one journal commit.
#[derive(Debug)]
pub enum Store {
    /// This whole transaction is durable.
    Committed { number: u64, fill: u64 },
    /// This transaction failed and no later held output may leave.
    Failed { number: u64 },
}

/// The application's part of a host call, kept inert until the fleet admits it.
#[derive(Debug)]
pub enum CallBody {
    Read { read: observability::Read, description: jig_domain_contract::effects::Effect },
    Effect { effect: infrastructure::Effect, proposal: Option<Box<[u8]>> },
}

#[derive(Debug)]
pub struct StagedCall {
    pub key: core::CallKey,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub input: Box<[u8]>,
    pub deadline: Duration,
    pub body: CallBody,
}

/// Inputs to the reference root; protocol adapters supply typed child values.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "the engine port crosses whole, without a second allocation")]
pub enum Event {
    /// Watch a typed connector subject, named within the client's declared scope.
    WatchApplication {
        watcher: Token,
        sign_in: u64,
        scope: jig_domain_core::people::ApplicationScope,
        subject: ClientSubject,
        window: core::documents::Window,
    },
    /// Read a typed connector document without a key.
    ReadApplication {
        reply: ReplyTo,
        sign_in: u64,
        scope: jig_domain_core::people::ApplicationScope,
        subject: ClientSubject,
    },
    /// A decoded infrastructure request with its protocol encoding's digest.
    Application {
        reply_to: ReplyTo,
        sign_in: u64,
        key: [u8; 16],
        project: u32,
        digest: [u8; 32],
        value: infrastructure::ApplicationRequest,
    },
    /// One input to the engine, by its own port.
    Jig(core::Event),
    /// One input to each configured connector.
    Observability(observability::Event),
    Infrastructure(infrastructure::Event),
    StagedCall {
        channel: Channel,
        call: Box<StagedCall>,
    },
    Store(Store),
    /// A decoded infrastructure effect with the core's caller envelope.
    Effect {
        to: ReplyTo,
        key: core::CallKey,
        effect: infrastructure::Effect,
        deadline: Wall,
        proposal: Option<Box<[u8]>>,
    },
}

/// A timer retains its owner's identity through the root's admission.
#[derive(Clone, Copy, Debug)]
pub enum Timer {
    /// A core child selected by the timer adapter.
    Core(core::Timer),
    /// Observability's retry deadline.
    Observability,
    /// Infrastructure's retry deadline.
    Infrastructure,
    /// Finishing while the engine stops, without firing an engine timer.
    Finish,
}

/// The journal is the only source of root outputs.
#[derive(Debug)]
pub enum Output {
    /// One whole connector-owned document held behind the journal's barrier.
    ApplicationDocument {
        watcher: Token,
        document: ClientDocument,
    },
    /// Infrastructure's own outcome, released only by the commit barrier.
    Application {
        to: ReplyTo,
        outcome: infrastructure::ApplicationOutcome,
    },
    /// One atomic transaction, numbered by the journal.
    Commit {
        number: u64,
        writes: Queue<Write>,
    },
    /// A delivery to an engine peer, kept at the engine's mark.
    Jig(Peer),
    /// A connector's output, at the mark given by the connector.
    Observability(ObservabilityOutput),
    Infrastructure(infrastructure::Held),
    /// Feed this continuation back at its place among the released outputs.
    ToChild(Box<Event>),
    /// A failed journal commit or refused restart stopped this engine.
    Stop,
}

/// Observability has both held outputs and outputs through the door.
#[derive(Debug)]
pub enum ObservabilityOutput {
    Held(observability::Held),
    Now(observability::Now),
}

/// Each connector owns its typed client subject; the root reads its variant only.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ClientSubject {
    Infrastructure(infrastructure::ClientSubject),
    Observability(observability::ClientSubject),
}

/// The journal's owned assembly of either connector's document.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ClientDocument {
    Infrastructure(Box<infrastructure::ClientDocument>),
    Observability(Box<observability::ClientDocument>),
}
