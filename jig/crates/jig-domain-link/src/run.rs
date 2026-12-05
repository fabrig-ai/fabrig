//! Run assignments, retained turns and answers (jig/docs/design/domain/hosts/hub.md, 1).
use crate::{Grant, KeptPart, ModelFailure};
use alloc::boxed::Box;
use skein_lib::{Duration, Token};

/// The ask for live content: one boolean per kind (domain/hosts/README.md, section 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LiveAsk {
    pub text: bool,
    pub reasoning: bool,
    pub input: bool,
}
impl LiveAsk {
    pub const NONE: LiveAsk = LiveAsk { text: false, reasoning: false, input: false };
}

/// A start's inbox message, oldest first (domain/hosts/README.md, section 7).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct StartMessage {
    pub name: Token,
    pub sender: Box<[u8]>,
    pub words: Box<[u8]>,
    pub finish_requested: bool,
}

/// What the core gives the host for one run (domain/hosts/README.md, section 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct RunAssignment {
    pub identity: [u8; 16],
    /// The engine's names for the run and for this attempt at it.
    pub run: Token,
    pub attempt: Token,
    /// Nothing when the run has no workspace items to prepare.
    pub workspace: Option<Workspace>,
    /// Whether the workspace must save unfinished work before release.
    pub save: bool,
    pub live: LiveAsk,
    /// What the agent's run is given, passed through.
    pub charter: Box<[u8]>,
    pub grants: Box<[Grant]>,
}

/// An assignment with the conversation state the agent consumes (domain/hosts/README.md, 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Assignment {
    pub messages: Box<[StartMessage]>,
    pub assignment: RunAssignment,
    /// Ordered committed turn bodies. An empty list starts a fresh conversation.
    pub turns: Box<[Box<[u8]>]>,
    /// Calls settled after the last committed turn, in commit order.
    pub answered: Box<[AnsweredCall]>,
    pub parts: Box<[KeptPart]>,
    pub tell_parts: bool,
}

/// A call committed after the last turn, to tell the next activation.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct AnsweredCall {
    /// The run's opaque call name.
    pub name: Box<[u8]>,
    /// The host tool's name as declared by the charter.
    pub tool: Box<[u8]>,
    pub answer: SettledAnswer,
}

/// The committed answer to a host call or workspace delivery.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum SettledAnswer {
    /// A host tool's answer, including whether it is an error.
    Host { error: bool, body: Box<[u8]> },
    /// A workspace delivery's outcome and opaque, versioned evidence for replay.
    Delivery { outcome: DeliveryOutcome, evidence: Box<[u8]> },
}

/// A turn's cumulative spend and last read message name are opaque accounting.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Turn {
    pub opens_window: bool,
    pub refused: Box<[Refused]>,
    pub turn: u32,
    pub spent: u64,
    pub read: Option<Token>,
    pub body: Box<[u8]>,
}

/// The part of a run's budget that ran out, and its configured bound.
/// See `jig/docs/design/domain/tasks/lifecycle.md`, 12.1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunBound {
    Turns(u32),
    Time(Duration),
    Spend(u64),
}

/// Descriptions of background commands cut short, in start order.
pub type CutDescriptions = Box<[Box<[u8]>]>;

/// What stopped the run, independent of how its outcome settles the task.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunStop {
    bound: Option<RunBound>,
    cut: CutDescriptions,
}

impl RunStop {
    pub const COMMANDS: u32 = 16;
    pub const DESCRIPTION_BYTES: u32 = 256;

    #[must_use]
    pub fn empty() -> Self {
        Self { bound: None, cut: Box::new([]) }
    }

    /// Keep up to 16 descriptions in start order, each whole UTF-8 of at most 256 bytes.
    #[must_use]
    pub fn new(bound: Option<RunBound>, cut: CutDescriptions) -> Option<Self> {
        if cut.len() > skein_lib::length::usize_of(Self::COMMANDS) {
            return None;
        }
        for description in &cut {
            if description.len() > skein_lib::length::usize_of(Self::DESCRIPTION_BYTES)
                || !skein_lib::bytes::is_utf8(description)
            {
                return None;
            }
        }
        Some(Self { bound, cut })
    }

    #[must_use]
    pub fn into_parts(self) -> (Option<RunBound>, CutDescriptions) {
        (self.bound, self.cut)
    }

    #[must_use]
    pub fn owned_bytes(&self) -> u64 {
        cut_bytes(&self.cut)
    }
}

/// Owned bytes in the description array and its contents, not its inline handle.
#[must_use]
pub fn cut_bytes(cut: &[Box<[u8]>]) -> u64 {
    use skein_lib::length::len_u64;
    let mut bytes = len_u64(size_of_val(cut));
    for description in cut {
        bytes = bytes.checked_add(len_u64(description.len())).expect("allocated descriptions fit in u64");
    }
    bytes
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunAnswer {
    pub read: Option<Token>,
    pub refused: Box<[Refused]>,
    pub turns: u32,
    pub spent: u64,
    pub ending: Ending,
    pub bound: Option<RunBound>,
    pub cut: CutDescriptions,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ending {
    Refused(Refusal),
    Ended { outcome: Box<[u8]>, work: Work },
    Parked { work: Work },
    Failed { failure: Failure, detail: Box<[u8]>, work: Work, model: Option<ModelFailure> },
}

/// The application's workspace items, held by its root.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Workspace {
    /// The task whose runs may reuse the workspace.
    pub workstream: u64,
    /// The root's token for the application's bounded workspace items.
    pub items: Token,
}

/// The result of making a delivery through an application's workspace.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeliveryOutcome {
    Delivered,
    Nothing,
    Stale,
    Refused,
    Failed,
}

/// Why an inbound event was not passed on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MessageRefusal {
    /// It holds more bytes than the limits allow.
    TooLarge,
    /// The run is not live yet, and holds as many events as it may.
    Full,
    NameInUse,
    /// The run is ending.
    Ending,
}

/// The root's tokens for what a run delivered and saved on its workspace.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Work {
    pub left: Option<Token>,
    pub saved: Option<Token>,
}

/// Why an assignment was refused.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    /// The engine could not translate this assignment for this channel.
    Untranslated(Box<[u8]>),
    /// A payload carries a wire version this worker cannot read.
    Version(Mismatch),
    /// Every slot is taken (by a run hosted, or one whose answer the engine
    /// has yet to acknowledge), the run is hosted already under another
    /// attempt that has not answered yet, or the host is shutting down. A
    /// later retry, on this host or another, may find room.
    Busy,
    /// The assignment does not fit the limits.
    Invalid(Invalid),
}

/// The wire and both sides' versions (protocol/channel/wires.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Mismatch {
    pub wire: Box<[u8]>,
    pub version: u16,
    pub worker_version: u16,
}

impl Mismatch {
    /// The operator reason shared by the retry notice and the engine's log.
    #[must_use]
    pub fn reason(&self) -> Box<[u8]> {
        let version = skein_lib::Decimal::of(u64::from(self.version));
        let worker_version = skein_lib::Decimal::of(u64::from(self.worker_version));
        let parts: [&[u8]; 6] = [
            b"version mismatch: ",
            &self.wire,
            b" ",
            version.as_bytes(),
            b", the worker reads ",
            worker_version.as_bytes(),
        ];
        let mut length = 0_usize;
        for part in parts {
            length = length.checked_add(part.len()).expect("bounded mismatch reason");
        }
        let mut writer = skein_lib::Writer::new(length);
        for part in parts {
            writer.put(part).expect("measured mismatch reason");
        }
        writer.finish()
    }
}

/// What about an assignment does not fit the limits.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Invalid {
    /// The agent refused the start; its words are for operators.
    Start {
        cause: StartCause,
        why: Box<[u8]>,
    },
    /// The charter holds more bytes than a run may.
    Charter,
    Transcript,
    Grants,
    Messages,
}

/// Why a hosted run failed (domain/hosts/hub.md): what the engine acts on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Failure {
    /// Its workspace could not be prepared.
    Unprepared(Preparation),
    /// The run failed, as it reports it.
    Run(RunFailure),
    /// Its agent failed.
    Agent(AgentFailure),
    /// It was cancelled.
    Cancelled(Reason),
}

/// Why a workspace could not be prepared.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preparation {
    /// A later attempt may work.
    Transient,
    /// A resource needs a change before another attempt can work.
    Permanent { resource: Option<Token> },
}

/// Why a run failed, as it reports it (domain/hosts/hub.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunFailure {
    /// A configured bound refused the run's model call (domain/hosts/hub.md, 3).
    Exceeded(Exceeded),
    /// The LLM could not do the work.
    Model,
    /// The run's budget ran out.
    Budget,
    /// The LLM did not keep to the run's rules.
    Policy,
    /// The run was cancelled.
    Cancelled,
    /// The run's target changed since it started.
    Stale,
    /// The run's account reached its provider limit; `reset`, when the
    /// provider gave one, is how long until it lifts.
    Limited { account: u32, reset: Option<Duration> },
    /// The provider refused the run's account.
    Refused { account: u32 },
    /// The saved history cannot be resumed; prepare afresh with its tail.
    Transcript,
    /// The run's program started without its agent's tools: a fault of its place (domain/hosts/hub.md, 3).
    Untooled,
}

/// How an agent failed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AgentFailure {
    /// It could not be started.
    Unstarted,
    /// It exited without saying how its run finishes.
    Exited,
    /// It broke the channel's rules, or said more than the limits allow.
    Rules,
    /// The watchdog stopped it: no progress.
    NoProgress,
    /// The watchdog stopped it: past its wall time.
    WallTime,
}

/// Why a run was cancelled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Reason {
    /// The engine cancelled it.
    Engine,
    /// A worker root lost contact with the core for longer than the grace.
    Contact,
    /// The root is shutting down.
    Shutdown,
}

/// A message refusal carried by its next turn or answer (domain/hosts/hub.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Refused {
    pub name: Token,
    pub reason: MessageRefusal,
}

/// Why the agent refused a start, independent of its diagnostic bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StartCause {
    Other,
    Grants,
    /// Smith refused the saved history before activation.
    Transcript,
}

/// A configured bound a run's model call met, and that bound's configured
/// value in its own unit: never a measured size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Exceeded {
    pub bound: Bound,
    pub value: u64,
}

/// A configured bound on a model call.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Bound {
    /// The model's reasoning, per item or in all: bytes.
    Reasoning,
    /// The model's other replay metadata: bytes.
    Metadata,
    /// The items of the model's answer: a count.
    Items,
    /// The model's answer: bytes.
    Answer,
    /// The tools offered to the model: a count.
    Tools,
    /// The messages and blocks one request carries: a count of both.
    HistoryItems,
    /// The run's retained history, which compaction could not bring under
    /// one of its configured ceilings: on messages, on blocks or on bytes.
    /// The value is that ceiling, and the bound doesn't name its unit.
    History,
    /// The model's window: tokens.
    Window,
    /// The model's declared output ceiling: tokens.
    Output,
}
