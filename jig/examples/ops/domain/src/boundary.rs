//! The root wraps its children's vocabulary. Replace the connector arms when
//! copying this application; keep Store and Released (domain/root.md, 2–4).
use crate::{Range, Write};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::host::{self, Assembled, Channel, Hosting};
use jig_domain_fleet as fleet;
use jig_domain_link::LinkDown;
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Duration, Queue, ReplyTo, Token, Wall};

/// One store response, belonging to its named owner.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "store replies carry the core's bounded proposal event whole")]
pub enum Store {
    /// This whole transaction is durable.
    Committed { number: u64, fill: u64 },
    /// This transaction failed and no later held output may leave.
    Failed { number: u64 },
    /// A child-specific loaded page in the core's vocabulary.
    Loaded(core::Event),
    /// An answer on the engine’s store port.
    Engine(core::engine::store::In),
}

/// A released output addressed to a child; iterate feeds it back as one event.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "a released continuation moves once, whole, through the journal")]
pub enum Released {
    /// A core continuation.
    Core(core::Event),
    /// One infrastructure entry may now be made.
    Infrastructure(infrastructure::Event),
    /// One observability entry may now be made.
    Observability(observability::Event),
    /// A claimed run or job assembled for placement.
    Hosting(Assembled),
    /// Charter encoding failed for the committed assignment.
    Unencodable { channel: Channel, run: Token, attempt: Token },
    /// A durable engine output for a numbered connector.
    Connector(jig_domain_contract::Connector, jig_domain_contract::Released),
    /// Resume the start after its decision is durable.
    Resume(core::engine::Resume),
}

/// The application's part of a host call, kept inert until the fleet admits it.
#[derive(Debug)]
pub enum CallBody {
    Read(observability::Read),
    Effect { effect: infrastructure::Effect, proposal: Option<Box<[u8]>> },
}

#[derive(Debug)]
pub struct StagedCall {
    pub key: core::CallKey,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub deadline: Duration,
    pub body: CallBody,
}

/// Inputs to the reference root; protocol adapters supply typed child values.
#[derive(Debug)]
pub enum Event {
    /// Watch a typed connector subject, named within the client's declared scope.
    WatchApplication {
        watcher: Token,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
        subject: ClientSubject,
        window: core::documents::Window,
    },
    /// Read a typed connector document without a key.
    ReadApplication {
        reply: ReplyTo,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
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
    /// A typed core input, including authenticated parties.
    Core(core::Event),
    /// An input addressed to an engine port.
    Engine(core::engine::In),
    /// Observability's typed protocol input.
    Observability(observability::Event),
    /// Infrastructure's typed protocol input.
    Infrastructure(infrastructure::Event),
    /// One input from the workers' channel or its answer reader.
    Host {
        channel: Channel,
        input: host::In,
    },
    StagedCall {
        channel: Channel,
        call: Box<StagedCall>,
    },
    /// A typed store terminal or page.
    Store(Store),
    /// A child-addressed output released by the journal.
    Released(Released),
    /// Begin the core's cold-start script.
    Restart {
        pending: bool,
    },
    /// One due core timer.
    Timer(core::Timer),
    /// One observability retry deadline.
    ObservabilityTimer,
    /// One infrastructure retry deadline.
    InfrastructureTimer,
    /// A connector read decoded outside the root, with its authenticated task.
    ConnectorRead {
        to: ReplyTo,
        task: u64,
        name: Box<[u8]>,
        tool: Box<[u8]>,
        read: observability::Read,
    },
    /// A rendered answer returns by the engine's hosts port.
    Hosting(Hosting),
    /// A rendered no-record answer, for a read or an undecodable call.
    CallAnswered {
        to: ReplyTo,
        call: core::SettledCall,
    },
    /// A decoded infrastructure effect with the core's caller envelope.
    Effect {
        to: ReplyTo,
        key: core::CallKey,
        effect: infrastructure::Effect,
        deadline: Wall,
        proposal: Option<Box<[u8]>>,
    },
}

/// One delivery to a host on the workers' channel.
#[derive(Debug)]
pub enum HostOutput {
    Link(LinkDown),
    TurnBusy { run: Token, attempt: Token, turn: u32 },
    PartBusy { run: Token, attempt: Token, part: u32 },
    Refuse { hello: Option<fleet::HelloRefused> },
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
}

/// The journal is the only source of root outputs.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "the journal owns complete concrete outputs")]
pub enum Output {
    /// A made project, released after its commit.
    ProjectMade { project: u32 },
    /// One whole connector-owned document held behind the journal's barrier.
    ApplicationDocument { watcher: Token, document: ClientDocument },
    /// One connector-owned read terminal after all reflected commits are durable.
    ApplicationRead { reply: ReplyTo, answer: Result<ClientDocument, ClientMissing> },
    /// A connector refused an incident association; the journal preserves the reason.
    IncidentAssociationRefused { task: u64, step: u64, reason: observability::AssociationRefusal },
    /// Infrastructure's own outcome, released only by the commit barrier.
    Application { to: ReplyTo, outcome: infrastructure::ApplicationOutcome },
    /// One atomic transaction, numbered by the journal.
    Commit { number: u64, writes: Queue<Write> },
    /// Load the connector's own records.
    ConnectorLoad(Range),
    /// A core-owned store read, routed by its variant.
    CoreLoad(core::Now),
    /// Core output for its party, view, note or external protocol owner.
    Core(core::Held),
    /// A held engine store request, released after preceding commits.
    Store(core::engine::store::Out),
    /// Core output with no durable dependency, such as a view fact.
    Now(core::Now),
    /// A host response for the protocol stand to render.
    Assemble(host::Assemble),
    /// A report for the application, released at the engine's mark.
    EngineApplication(core::engine::application::Out),
    /// An immediate request to the accounts component.
    Account(jig_domain_accounts::Request),
    /// One request to the shared production's observability API.
    Observability(observability::SystemRequest),
    /// One request to the shared production's infrastructure API.
    Infrastructure(infrastructure::SystemRequest),
    /// A bounded read answer, with no state-changing effect.
    Read { owner: Token, bytes: Box<[u8]> },
    /// An encoded delivery or channel notice to a host.
    Host { channel: Channel, output: HostOutput },
    /// Feed this released continuation back as an event.
    ToChild(Released),
    /// A failed journal commit or refused restart stopped this engine.
    Stop,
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

/// A connector-owned read's total refusal translation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClientMissing {
    Unknown,
    NotAllowed,
}
