//! Typed host requests and deliveries of the engine root.
use crate::{Call, SeeAnswer, SeePage};
use alloc::boxed::Box;
use jig_domain_core::{SettledAnswer, SettledCall};
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain_see::{ForgePerson, OfferedModel, ProjectPerson, RepositoryIdentity};
use temper_engine_domain_store::{CallAnswer, CallKey};
use temper_engine_domain_ways::{CopyWays, WaysDocument};

/// A call read at the protocol boundary, before the fleet fences it.
#[derive(Hash, Debug)]
pub struct IncomingCall {
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    /// The input as the run wrote it.
    pub input: Box<[u8]>,
    pub writes: bool,
    pub deadline: Duration,
    pub decoded: CallInput,
    pub start_contract: bool,
}

#[derive(Hash, Debug)]
pub enum CallInput {
    Tool(Call),
    /// An engine operation or read, with the settings renderer's offset beside it.
    Jig {
        decoded: jig_domain_core::engine::host::Decoded,
        from: u32,
    },
    Answered(SettledAnswer),
}

/// Root to protocol: decode an authorized settings note.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum HostRequest {
    /// Decode a whole authorized settings note, without the model call's payload ceiling.
    SettingsNote { to: ReplyTo, call: Box<Call>, body: Box<[u8]> },
}

/// The caller's current asking route, beside its stored judgement
/// (temper/docs/design/domain/agent/tools.md, HOW names the one way its caller can ask).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AskHow {
    Message,
    Person(u64),
    None,
}

/// The owned answer to a `read_ways` call (temper/docs/design/domain/agent/tools-ways.md, 2–5).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum WaysAnswer {
    /// The project's ways document for the reader.
    Ways(Box<WaysDocument>),
    /// The run's task and its copy judged at the saved head.
    Copy { task: u64, judged: Box<CopyWays> },
    /// The stock files the copy lacks at its saved head.
    Take(Box<TakenStock>),
    /// Any form refused, printed as it is.
    Refused(Box<[u8]>),
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct TakenStock {
    pub commit: skein_forge::api::Commit,
    pub task: u64,
    pub name: Box<[u8]>,
    pub kind: StockKind,
    pub files: Box<[TakenFile]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StockKind {
    Way,
    Charter,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct TakenFile {
    pub path: Box<[u8]>,
    /// The whole file, or the words explaining why it can't be given.
    pub content: Result<Box<[u8]>, Box<[u8]>>,
}

/// Root to protocol after the decision commits: render a decided call's
/// answer, or carry a workspace delivery's settled answer to its host, which
/// the hub's link names only as text (jig's `domain/hosts/README.md`, 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum HostDelivery {
    /// A push admission's answer, after its write record has committed.
    Asked {
        refused_at_fence: bool,
        asking: crate::wire::Asking,
        answer: crate::wire::Answer,
    },
    /// The fleet refused this file ask before connector admission. Its typed
    /// refusal only answers the link; it must not re-enter the attempt fence.
    FileAskRefused {
        asking: crate::wire::Asking,
    },
    /// Settings reads have no durable call part; inventories include project repositories and people.
    Settings {
        to: ReplyTo,
        answer: Box<jig_domain_core::SettingsAnswer>,
        repositories: Box<[RepositoryIdentity]>,
        people: Box<[ProjectPerson]>,
        forge_people: Box<[ForgePerson]>,
        offer: Box<[OfferedModel]>,
        application: Option<temper_engine_domain_forge::settings::SizedValue>,
        from: u32,
        requested: Option<u64>,
    },
    /// A `see` read's answer (domain/agent/ask-temper.md, 1).
    See {
        to: ReplyTo,
        line: Box<[u8]>,
        from: u32,
        page: Option<SeePage>,
        answer: Box<SeeAnswer>,
    },
    /// A `read_ways` answer before printing and paging, not kept as a named call.
    Ways {
        to: ReplyTo,
        from: u32,
        room: u32,
        answer: WaysAnswer,
    },
    Render {
        to: ReplyTo,
        key: CallKey,
        name: Box<[u8]>,
        tool: Box<[u8]>,
        read: Option<Box<skein_forge::api::Read>>,
        job: Option<skein_forge::api::JobAttempt>,
        page: Option<(u32, u32)>,
        ask: AskHow,
        start_view: bool,
        answer: CallAnswer,
    },
    /// The committed typed word before transport rendering.
    Message {
        channel: Token,
        run: Token,
        attempt: Token,
        word: jig_domain_contract::ops::Word,
    },
    Answer {
        channel: Token,
        task: u64,
        attempt: u64,
        name: Box<[u8]>,
        call: SettledCall,
    },
}
