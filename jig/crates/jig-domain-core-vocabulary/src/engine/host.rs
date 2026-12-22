//! The engine's in-process hosts' port.

use super::Class;
use crate::vocabulary::Claimed;
use crate::{Assignment, CallKey, CallPart, Carrying, Guide, Model, SettledAnswer, SettledCall};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{Connector, ops};
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, ReplyTo, Token};

/// The workers' channel's name for a link.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Channel(pub Token);

#[derive(Hash, Debug)]
pub enum In {
    Hello { worker: u32, hello: link::Hello },
    Up(link::LinkUp),
    Call(Box<Call>),
    Model { run: Token, attempt: Token, call: Box<[u8]>, model: Box<[u8]> },
    Ask(Box<Ask>),
    Ended(Box<Ended>),
    Guides { run: Token, attempt: Token, guides: Box<[Guide]> },
    Mismatch,
    Lost,
}

impl In {
    /// This input's admission class.
    #[must_use]
    pub fn class(&self) -> Class {
        match self {
            Self::Call(_) | Self::Model { .. } | Self::Ask(_) => Class::New,
            Self::Up(up) => {
                if up.new_work() {
                    Class::New
                } else {
                    Class::Taken
                }
            }
            Self::Hello { .. } | Self::Mismatch | Self::Lost | Self::Ended(_) | Self::Guides { .. } => Class::Taken,
        }
    }
}

/// A decoded answer, ready for the fleet's attempt fence.
#[derive(Hash, Debug)]
pub struct Ended {
    pub run: Token,
    pub attempt: Token,
    pub answer: Answer,
    /// The protocol's reading of a result or ending. Otherwise the engine reads it.
    pub end: Option<tasks::End>,
    /// The bound reached and background work cut short, where the host reports them.
    pub stopped: tasks::RunStop,
    pub saved: Option<Box<[tasks::SavedResource]>>,
    pub invalid_saved: bool,
    /// The application's parts exceeded their bounds.
    pub invalid: bool,
    /// An application part kept inert by the root for this connector.
    pub part: Option<(Connector, Token)>,
}

#[derive(Hash, Debug)]
pub enum Answer {
    Run(Box<link::RunAnswer>),
    Job(Box<link::JobEnding>),
}

/// A host call decoded on arrival, ready for the fleet's fence.
#[derive(Hash, Debug)]
pub struct Call {
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    /// The input as the run wrote it.
    pub input: Box<[u8]>,
    pub writes: bool,
    pub deadline: Duration,
    pub decoded: Decoded,
}

#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "the read moves whole from its already boxed call")]
pub enum Decoded {
    Act {
        completion: u32,
        position: u32,
        op: Box<ops::Op>,
        carrying: Option<Carrying>,
    },
    Read {
        completion: u32,
        position: u32,
        standing: crate::reads::Standing,
        read: crate::reads::Read,
    },
    /// The root keeps the typed request under `owner` until take-up or drop.
    Staged {
        completion: u32,
        position: u32,
        connector: Connector,
        owner: Token,
        /// Whether this tool uses a named call record, rather than reading afresh.
        recorded: bool,
        /// The jig checks whose operands the decoder could name.
        checks: Box<[CallCheck]>,
        /// Task numbers read by the connector, bounded by `tasks.references`.
        named_tasks: Box<[u64]>,
        /// The question the call names as one it answers on behalf of its calling task.
        answers: Option<u64>,
    },
    /// The protocol layer answered the call itself, including decode errors.
    Answered(SettledAnswer),
}

/// An engine judgement over a staged call, in jig's vocabulary rather than the connector's.
#[derive(Hash, Debug)]
pub enum CallCheck {
    Tool(crate::ToolKind),
    /// A named charter may substitute an offered family, or must offer the ordinary one.
    CharterTool {
        charter: u32,
        tool: crate::ToolKind,
        instead: Option<crate::ToolKind>,
    },
    Note(ops::notes::Scope),
    Read(Box<authority::Effect>),
    RunWrite(Box<authority::Effect>),
    Choice {
        charter: u32,
        choice: tasks::LlmChoice,
    },
    Delegate(Box<[authority::Delegate]>),
}

/// The check that stopped a call, including facts a renderer cannot recover from the verdict.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct AdmissionRefusal {
    /// Zero-based position in `Decoded::Staged::checks`.
    pub check_position: usize,
    pub refused: ops::Refused,
    pub detail: AdmissionDetail,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum AdmissionDetail {
    Tool(crate::ToolFamily),
    Note(ops::notes::Scope),
    Read,
    RunWrite,
    Choice { charter: u32, speed: Option<skein_lib::Name<32>> },
    Delegation(Box<[authority::ExecutorFinding]>),
}

/// A host application ask decoded on arrival, ready for the fleet's fence.
#[derive(Hash, Debug)]
pub struct Ask {
    pub run: Token,
    pub attempt: Token,
    pub number: u64,
    pub decoded: Asked,
}

#[derive(Hash, Debug)]
pub enum Asked {
    /// The root keeps the typed ask under `owner` until take-up or drop.
    Staged {
        connector: Connector,
        owner: Token,
        /// Task numbers read by the connector, bounded by `tasks.references`.
        named_tasks: Box<[u64]>,
        /// The connector needs workspace inputs to finish a surviving attempt's work.
        workspace: bool,
    },
    /// The protocol layer answered the ask itself, including decode errors.
    Answered(link::AskAnswer),
}

#[derive(Hash, Debug, PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "the read moves whole into the engine")]
pub enum Hosting {
    Assembled(Assembled),
    Answered {
        to: ReplyTo,
        answer: Option<SettledCall>,
    },
    /// The protocol layer rendered the answer to a recorded call.
    Rendered {
        to: ReplyTo,
        key: CallKey,
        call: SettledCall,
    },
    Asked {
        channel: Channel,
        run: Token,
        attempt: Token,
        number: u64,
        answer: link::AskAnswer,
    },
    /// An act translated with the application's own state.
    Act {
        act: Box<ops::Act>,
        carrying: Option<Carrying>,
        models: Box<[Box<[u8]>]>,
    },
    /// The application answers a question as the run whose named call it judged.
    ApplicationAnswer {
        to: ReplyTo,
        key: CallKey,
        project: u32,
        asker: u64,
        question: u64,
        words: Box<[u8]>,
    },
    /// The application makes a person card for a question held by the run's conversation.
    ApplicationCard {
        to: ReplyTo,
        key: CallKey,
        project: u32,
        asker: u64,
        question: u64,
        words: Box<[u8]>,
    },
    /// A read translated with the application's own state.
    Read {
        reader: crate::reads::Reader,
        read: crate::reads::Read,
    },
    /// One root-translated named-call answer that needs a durable core decision.
    Decided {
        to: ReplyTo,
        key: CallKey,
        part: CallPart,
    },
    /// Keep the core part of a named answer whose reply the connector relays.
    /// Replies with `requests::Ask::Kept` only if the call was recorded.
    ConnectorDecided {
        connector: Connector,
        key: CallKey,
        part: CallPart,
    },
    /// Check a bounded entry already loaded for a call, after take-up.
    RecallLoadedNote {
        to: ReplyTo,
        task: u64,
        attempt: u64,
        name: u64,
        revision: u32,
        entry: Option<Box<notes::Entry>>,
    },
    /// Subscribe to an offered connector topic after checking every read resource.
    Subscribe {
        to: ReplyTo,
        key: CallKey,
        connector: u16,
        topic: u64,
        resources: Box<[authority::Effect]>,
    },
}

impl Hosting {
    /// This input's admission class.
    #[must_use]
    pub fn class(&self) -> Class {
        match self {
            Self::Act { act, .. } => {
                if crate::vocabulary::act_new_work(act) {
                    Class::New
                } else {
                    Class::Taken
                }
            }
            Self::Read { .. } | Self::Subscribe { .. } => Class::New,
            Self::Assembled(_)
            | Self::Answered { .. }
            | Self::Rendered { .. }
            | Self::Asked { .. }
            | Self::RecallLoadedNote { .. }
            | Self::Decided { .. }
            | Self::ApplicationAnswer { .. }
            | Self::ApplicationCard { .. }
            | Self::ConnectorDecided { .. } => Class::Taken,
        }
    }
}

/// What the root assembles or renders for a host, at the mark of the engine's decision.
#[derive(Hash, Debug)]
pub enum Assemble {
    Claimed(Box<Claimed>),
    /// A proof standing at startup, before the restored runs can make calls.
    ProofRestored {
        task: u64,
        attempt: u64,
        tools: tasks::Tools,
        project: u32,
        requester: tasks::Party,
        executor: tasks::Executor,
        contract: tasks::Contract,
    },
    /// The engine no longer keeps this attempt's proof.
    ProofDropped {
        task: u64,
        attempt: u64,
    },
    /// A named core call answer, assembled and delivered after its decision commits.
    Answer {
        to: ReplyTo,
        key: CallKey,
        part: CallPart,
        /// Named executor findings of a fresh delegation refusal, in check order. Never recorded.
        executors: Box<[authority::ExecutorFinding]>,
    },
    /// An unrecorded run read leaves immediately.
    Read {
        to: ReplyTo,
        key: CallKey,
        kind: crate::reads::RunReadKind,
        answer: Box<crate::reads::Answer>,
        settings: Option<Box<SettingsFacts>>,
    },
    /// An effect wait or capacity refusal changed no durable state.
    Effect {
        to: ReplyTo,
        key: CallKey,
        part: CallPart,
    },
    /// An unrecorded settings proposal refusal, for the host to render.
    CharterRoom {
        to: ReplyTo,
        key: CallKey,
        failure: crate::settings::charter_room::Refusal,
    },
    /// The named call could not take a record place. Its busy reply is separate; no answer to this notice.
    CallRoomRefused {
        key: CallKey,
        tool: Box<[u8]>,
    },
    /// The call failed admission, or its rendered answer could not be kept.
    Refused {
        to: ReplyTo,
        key: CallKey,
        name: Box<[u8]>,
        tool: Box<[u8]>,
        /// Absent for a failure to keep a rendered answer.
        admission: Option<Box<AdmissionRefusal>>,
    },
    /// The checked result of `Hosting::RecallLoadedNote`, in the same step.
    LoadedNote {
        to: ReplyTo,
        recall: LoadedNote,
    },
    /// The notes child could not serve this named call yet; the host retries its name.
    NoteBusy {
        to: ReplyTo,
        key: CallKey,
    },
    /// Forget the application's assignment for a run the host never started.
    Dropped {
        task: u64,
    },
}

/// The result of checking a note for its calling run.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum LoadedNote {
    Missing,
    Inaccessible,
    Moved { revision: u32 },
    Entry(Box<notes::Entry>),
}

/// Facts a root needs when rendering settings or selecting an application-owned value.
#[derive(Hash, Debug)]
pub enum SettingsFacts {
    Inventory(SettingsInventory),
    Setting {
        project: u32,
        head: u32,
        /// Whether the application's addressed scope is a known project.
        scope_exists: bool,
    },
}

/// The caller's facts beside an authorized settings inventory. Its head is
/// `documents::Settings::newest` in the accompanying answer.
#[derive(Hash, Debug)]
pub struct SettingsInventory {
    pub project: u32,
    pub members: Box<[SettingsMember]>,
    pub payer: Option<tasks::Payer>,
    pub models: Box<[OfferedModel]>,
}

#[derive(Hash, Debug)]
pub struct SettingsMember {
    pub person: u64,
    pub role: jig_domain_people::Role,
    pub kind: jig_domain_people::Kind,
    pub identity: jig_domain_people::Identity,
}

/// Model names and effort choices in the caller's offer, in catalogue order.
#[derive(Hash, Debug)]
pub struct OfferedModel {
    pub name: Box<[u8]>,
    pub provider: Box<[u8]>,
    pub efforts: Box<[Box<[u8]>]>,
    pub effort: Option<Box<[u8]>>,
}

/// The application's answer to a committed claim.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Assembled {
    /// A run ready for placement.
    Run { assignment: Box<Assignment>, workstream: u64, kinds: fleet::Kinds, version: fleet::Version },
    /// A job ready for placement.
    Job(Box<Job>),
    /// Assembly failed before placement; the engine settles the attempt as permanent and unpriced.
    Refused {
        task: u64,
        attempt: u64,
        /// UTF-8 failure text, bounded by `tasks::REASON_BYTES`.
        reason: Box<[u8]>,
    },
}

/// A claimed job assembled by its application.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Job {
    pub task: u64,
    pub attempt: u64,
    pub workstream: u64,
    pub kind: link::JobKind,
    pub spec: Box<[u8]>,
    pub deadline: Duration,
    pub result: u32,
    pub grants: Box<[link::Grant]>,
    pub workspace: Option<Box<[u8]>>,
}

/// A resolved model read, before the service encodes it for the worker.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct GivenModel {
    pub run: Token,
    pub attempt: Token,
    pub call: Box<[u8]>,
    pub model: Model,
    pub account: u32,
}

#[derive(Hash, Debug)]
pub enum Down {
    /// The initial sources record carries the worker's admission; later messages do not.
    Link(link::LinkDown, Option<fleet::WorkerAdmission>),
    Assign(Box<Assignment>),
    AssignJob(Box<Job>),
    Message {
        run: Token,
        attempt: Token,
        word: tasks::Word,
    },
    Relayed {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        answer: Option<SettledCall>,
        source: RelaySource,
    },
    ModelGiven(Box<GivenModel>),
    TurnBusy {
        run: Token,
        attempt: Token,
        turn: u32,
    },
    OutputBusy {
        run: Token,
        attempt: Token,
        output: u32,
    },
    PartBusy {
        run: Token,
        attempt: Token,
        part: u32,
    },
    Refuse {
        hello: Option<fleet::HelloRefused>,
    },
}

/// Ownership of the relay's attempt on its channel when the engine gave it back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RelaySource {
    /// The retained live revision, where this attempt has provisional content.
    Owned {
        revision: Option<u64>,
    },
    Unowned,
}
