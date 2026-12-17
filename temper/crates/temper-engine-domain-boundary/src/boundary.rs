//! The engine boundary, wrapping its typed peers (jig's domain/root.md, 2).
//! Window pages carry whole or cut turns (temper/docs/design/domain/root.md, 7).
use crate::HostRequest;
use crate::{Delivery, Key, Range, Record, Write};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::accounts;
use jig_domain_core::brief;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::people;
use jig_domain_core::tasks;
use jig_domain_core::views;
use jig_domain_core::{ProcedureStep, RunCharter};
use jig_domain_host as host;
use jig_domain_link::Grant;
use skein_lib::{ReplyTo, Token, Wall};
use temper_engine_domain_forge as forge;
pub use temper_engine_domain_views::approvals::{
    ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize, Approvals, FollowNeed, StockNeed, YourReview,
};

/// A complete claim's assignment, root to worker after durability; its
/// brief sections are bounded by brief limits (domain/root-translation.md, 2.1 and 2.2).
/// The protocol layer encodes it as the hub's assignment, with the forge
/// workspace beside it as temper's application part (jig's
/// `protocol/channel/owners.md`, 1.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Assignment {
    /// Root-issued durable task number.
    pub task: u64,
    pub attempt: u64,
    /// The conversation's first attempt, shared by its resumes.
    pub conversation: u64,
    /// The core's ask for live content (jig's `domain/engine/executors.md`, 1).
    pub live: host::LiveAsk,
    /// Configured charter, never selected by the worker.
    pub charter: u32,
    /// Root-owned charter policy and task result contract for this activation.
    pub run: Box<RunCharter>,
    /// The task's requester at claim.
    pub requester: tasks::Party,
    /// Whether this task belongs to a work with recorded recipes.
    pub in_work: bool,
    /// Owned task, attempt and transcript-tail sections, at most brief `sections` and
    /// `brief_bytes`. Task/deployment lineage awaits its root route.
    pub sections: Box<[BriefSection]>,
    /// Whole unread words offered to this attempt, oldest first, at most the run's inbox.
    pub messages: Box<[tasks::Word]>,
    /// Writable repository tags whose workspace starts at the task's saved-work branch.
    pub saved: Box<[u64]>,
    /// The task holding the workspace, whose runs may reuse it: the hub's workstream.
    pub workstream: u64,
    /// Concrete forge checkouts and their claimed writer branches.
    pub workspace: ForgeWorkspace,
    /// Confinement selected for the task's project at this attempt's claim.
    pub confined: bool,
    /// Ordered opaque committed turn bodies of this task, empty for a fresh run.
    pub transcript: Box<[Box<[u8]>]>,
    pub parts: Box<[jig_domain_link::KeptPart]>,
    /// Named answers committed after the task's last accepted turn. The
    /// worker gives these to the new attempt before it can decide new calls.
    pub answered: Box<[crate::CallRecord]>,
    pub settled: Box<[jig_domain_core::Settled]>,
    /// Secret-free account and application credential grants; token bytes stay in the protocol.
    pub grants: Box<[Grant]>,
}

/// One root-owned section in a worker assignment (jig's domain/engine/briefs.md, section 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BriefSection {
    pub kind: BriefKind,
    pub body: BriefBody,
}

/// The core's typed section or a section owned by temper's forge connector.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BriefKind {
    Core(brief::Core),
    Forge(ForgeBriefKind),
}

/// The forge connector's brief section kinds.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ForgeBriefKind {
    Document(Box<[u8]>),
    Ci,
    Reviews,
    Pull,
    Change,
    Home,
    Exits,
    Documents,
    Ways,
    Recipes,
    Findings,
    DecidedItems,
}

/// Bytes handed to the worker, or why a section was unavailable.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BriefBody {
    Text(Box<[u8]>),
    Missing(brief::GatherMissing),
}

pub use temper_engine_domain_forge::workspace::{
    DocumentEdit, DocumentsChange, DocumentsItem, EditedDocument, ForgeRepository, ForgeStart, ForgeWorkspace,
};

pub use temper_engine_domain_store::{DocumentAction, FindingToolAnswer, FollowToolAnswer, RedToolAnswer};
pub use temper_engine_domain_translate::{
    Call, ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeLlm, EscalationDecision, FindingCall, FollowCall,
    KindValue, MessageForm, ProposalDecision, ProposedAction, RedCall, RememberAction, RoleWork, SeeGroup, SeePage,
    StartCall, Tool, WaysRead, asking, no_workspace,
};

/// A setup result contains no credential (protocol/credentials.md, 1).
#[derive(Hash, Debug)]
pub enum SetupOutcome {
    Done,
    Manifest { state: Box<[u8]> },
    Install { state: Box<[u8]>, url: Box<[u8]> },
}
#[derive(Hash, Debug)]
pub enum SetupEnd {
    Done { forge: u16, outcome: SetupOutcome },
    Stopped { forge: u16, reason: Box<[u8]> },
}
/// External inputs to the walking root (domain/root.md, 3). Admission is
/// `try_step`'s: an input the journal cannot take returns to its owner, and
/// store answers are always taken (jig's `domain/root.md`, 3).
/// The input union, with one variant for each typed peer.
#[derive(Hash, Debug)]
#[cfg_attr(
    any(target_pointer_width = "64", target_arch = "wasm32"),
    expect(
        clippy::large_enum_variant,
        reason = "worker inputs carry decoded calls inline; released workspaces need not pad the union"
    )
)]
pub enum Event {
    /// Take the checked at-once raises supplied by the service's environment.
    LimitsRaised,
    /// Terminal of the protocol-owned plan named by `run`.
    Setup {
        run: Token,
        end: SetupEnd,
    },
    Store(StoreInput),
    Worker(WorkerInput),
    Party(PartyInput),
    Account(accounts::Event),
    /// A generation named by temper's own credential source for one numbered
    /// application credential, a repository's git identity (domain/root-translation.md, 2.1).
    Credential {
        number: u32,
        generation: u64,
        valid: skein_lib::Duration,
    },
    Forge(Box<forge::Event>),
    Released(Released),
    Restart {
        pending: bool,
    },
    /// Iterate offers progress requested by ready owners.
    Resume,
    /// The service begins its drain (jig's `domain/engine/restart.md`, 5).
    Stop,
}
#[derive(Hash, Debug)]
pub enum StoreInput {
    Checkpointed {
        token: Token,
        checkpoint: Checkpointed,
    },
    CheckpointRefused {
        token: Token,
        why: CheckpointWhy,
    },
    /// The named map census (jig's protocol/store/growth.md, 1.3).
    Census(Box<core::documents::StoreCensus>),
    /// A startup page's missing owner, handed in before that page's Loaded.
    MissingLink {
        owner: Token,
        record: jig_domain_core::Key,
        target: jig_domain_core::Key,
    },
    Switched,
    Committed {
        /// Store-echoed positive commit number, at most the latest issued commit; older cumulative
        /// answers are inert.
        number: u64,
        /// The store's map bytes after this commit (jig's `protocol/store/growth.md`, 1.2).
        fill: u64,
    },
    Uncommitted {
        /// Store-echoed issued commit that failed; failures at/before durable progress or after
        /// stop are inert.
        number: u64,
    },
    Loaded {
        /// Echoed generational load token, fenced after its one terminal and reclaim.
        owner: Token,
        /// Owned decoded rows, at most `loads::Limits::rows` and `loads::Limits::reply_bytes`
        /// before restoration.
        rows: Box<[Record]>,
        /// Exclusive last-row continuation in the requested range, or terminal page.
        next: Option<Key>,
    },
    Unloaded {
        /// Echoed generational load token, fenced after its one terminal and reclaim.
        owner: Token,
    },
    /// A joined milestone-delegates load owned by the root.
    PartLoaded {
        waiter: Token,
        result: engine_store::Answer,
    },
    /// An answer on the engine’s store port.
    Engine(engine_store::In),
}

/// A worker channel's lifecycle and records, in the link's vocabulary
/// (jig's `domain/hosts/README.md`, 2, and `domain/hosts/hub.md`, 4).
#[derive(Hash, Debug)]
pub enum Link {
    Mismatch,
    Hello {
        worker: u32,
        hello: jig_domain_link::Hello,
    },
    /// A hello whose application record was read against the service's Git remotes.
    HelloWithBases {
        worker: u32,
        hello: jig_domain_link::Hello,
        bases: Box<[(skein_forge::api::Repository, skein_forge::api::Commit)]>,
    },
    /// One hub record; temper's parts ride beside an answer and are empty otherwise.
    Up {
        up: host::LinkUp,
        parts: Parts,
    },
    /// A host input decoded at the protocol boundary, with no application parts.
    Decoded(core::engine::host::In),
    /// A protocol-decoded answer and the part the root will stage for its connector.
    Ended {
        ended: Box<core::engine::host::Ended>,
        parts: Parts,
    },
    Lost,
}

/// Temper's application parts beside a hub answer, named by its work tokens
/// (jig's `protocol/channel/owners.md`, 1.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Parts {
    /// Outcomes for a copy's own record, rather than jig's saved-start resources.
    pub copy: Option<Box<forge::CopyWork>>,
    /// The documents save outcome, separate from the set of repository tags.
    pub documents: Option<Box<forge::CopyLanding>>,
    /// Full set of repository tags with saved work after this terminal, when the worker made
    /// a save; absent preserves the previous set.
    pub saved: Option<Box<[u64]>>,
    /// Last heads actually pushed by the worker, indexed by deployment repository tag.
    pub pushed: Box<[forge::Pushed]>,
    /// A permanent failure to prepare, naming its repository by tag.
    pub preparation: Option<Preparation>,
}

impl Parts {
    /// The answer's variable-length application parts fit their owners' limits.
    #[must_use]
    pub fn within(&self, saved: u32, pushed: u32) -> bool {
        let saved = match &self.saved {
            Some(tags) => tags.len() <= skein_lib::usize_of(saved),
            None => true,
        };
        let repositories = skein_lib::usize_of(pushed);
        let copy = match &self.copy {
            Some(work) => work.saved.len() <= repositories && work.replayed.len() <= repositories,
            None => true,
        };
        saved && self.pushed.len() <= repositories && copy
    }

    /// A record that carries no application part.
    #[must_use]
    pub fn none() -> Parts {
        Parts { copy: None, documents: None, saved: None, pushed: Box::new([]), preparation: None }
    }
}

/// Why a repository could not be prepared, permanently (protocol/channel.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preparation {
    /// The head that did not merge into this repository's base.
    Conflicted { tag: u64, head: skein_forge::api::Commit },
    /// The forge lacks what the assignment names for this repository.
    Missing { tag: u64, missing: Missing },
    /// The forge refused this repository's identity.
    Refused { tag: u64 },
}

/// What the forge lacks for a preparation (protocol/channel.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Missing {
    Repository,
    Branch,
    Commit,
}

/// A repository revision whose charter set was not taken.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectChartersDiagnostic {
    pub project: u32,
    pub revision: u64,
    pub fault: ProjectChartersFault,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProjectChartersFault {
    Unreadable { path: Box<[u8]>, line: u32, why: Box<str> },
    Refused(jig_domain_core::ProjectChartersFault),
}

/// A work's classes could not be read, so the project's classes were used.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkClassesDiagnostic {
    pub work: u64,
    pub way: Box<[u8]>,
    pub why: &'static str,
}

/// An observation of the root, which decides nothing (domain/root.md, 3, and domain/root-translation.md, 2.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Fact {
    ProjectCharters(ProjectChartersDiagnostic),
    WorkClassesUnreadable(WorkClassesDiagnostic),
    UnreadableAreas {
        project: u32,
        commit: skein_forge::api::Commit,
    },
    /// A forge table full past its bound or free again (protocol/service-process.md, 1.3).
    ForgeTable {
        words: Box<[u8]>,
    },
    /// A start step past the report bound (protocol/service-process.md, 1.3).
    StartWaiting {
        step: jig_domain_core::start::Phase,
        age: skein_lib::Duration,
        waits: Box<[u8]>,
    },
    /// The start's erasure of the retired drafter's notes.
    DrafterNotes {
        line: Box<[u8]>,
    },
    /// A forge's link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 1).
    ForgeLink {
        forge: u16,
        note: forge::LinkNote,
    },
    /// A person's own link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 2).
    PersonLink {
        forge: u16,
        person: u64,
        note: forge::PersonLinkNote,
    },
    /// A train's task make was refused (domain/landing-forming.md, 3).
    LandingRefused {
        task: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        why: Box<[u8]>,
        changes: Box<[u64]>,
    },
    LandingTableRefused {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        limit: u32,
        holders: Box<[u64]>,
        changes: Box<[u64]>,
    },
    LandingRead(temper_engine_domain_forge::LandingReadNote),
    LinkDisagreed {
        change: u64,
        named: u64,
        landing: Option<u64>,
    },
    ConversionAskDropped {
        change: u64,
        landing: u64,
        kind: &'static str,
    },
    /// Start's Link repairs (domain/landing-forming.md, 4).
    LandingUnmade {
        task: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        changes: Box<[u64]>,
        settled_entries: Box<[u64]>,
        readback: bool,
        landed: Box<[u64]>,
        unrecorded: Box<[u64]>,
    },
    HoldDropped {
        name: forge::Name,
        task: u64,
    },
    /// A forge read refused locally or by the connector, for operator diagnostics.
    ReadRefused {
        task: u64,
        attempt: u64,
        tool: Box<[u8]>,
        layer: &'static str,
        reason: &'static str,
        findings: Box<[jig_domain_core::authority::Finding]>,
        error: Option<skein_forge::api::Error>,
        job: Option<skein_forge::api::JobAttempt>,
    },
    /// A brief section's forge read failed (temper/docs/design/domain/forge/change/repairs.md).
    BriefReadRefused {
        task: u64,
        section: &'static [u8],
        stage: &'static str,
        reason: &'static str,
        heads: Option<(skein_forge::api::Commit, skein_forge::api::Commit)>,
        error: Option<skein_forge::api::Error>,
    },
    /// A branch head did not fit (temper/docs/design/domain/forge/keeping-up.md, 1).
    HeadRefused {
        task: Option<u64>,
        words: Box<[u8]>,
    },
    /// A whole brief failed with its count and fixed reason (jig/docs/design/domain/engine/briefs.md, 1.1).
    BriefFailed {
        task: u64,
        counts: &'static str,
        reason: Box<[u8]>,
    },
    /// A decoded call refused at admission, before any tool runs.
    CallAdmissionRefused {
        task: u64,
        attempt: u64,
        tool: Box<[u8]>,
        layer: &'static str,
        reason: &'static str,
    },
    /// A fenced answer reported a permanent preparation failure.
    PreparationFailed {
        task: u64,
        attempt: u64,
        preparation: Preparation,
    },
    /// The core refused a procedure's step; the root decides nothing (domain/root.md, 3, and domain/root-translation.md, 2.4).
    StepRefused {
        task: u64,
        step: u64,
        problem: tasks::Problem,
    },
}

#[derive(Hash, Debug)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(clippy::large_enum_variant, reason = "the bounded worker input carries the decoded host call inline")
)]
pub enum WorkerInput {
    /// An application ask decoded at the protocol boundary. `None` is a decode refusal.
    Ask { asking: crate::wire::Asking, decoded: Option<Box<crate::wire::Ask>> },
    /// The protocol encoded the root's application answer, sent through the fleet's fence.
    Asked { asking: crate::wire::Asking, answer: jig_domain_link::AskAnswer, refused_at_fence: bool },
    /// An authenticated opening, kept independently of the worker's hello (protocol/wires.md, 10.1).
    Opened { worker: Box<str>, statement: crate::WorkerStatement },
    /// A worker channel's hello, record or loss.
    Link { channel: Token, link: Link },
    /// The protocol read a host call on its way in.
    Call { channel: Token, call: Box<crate::IncomingCall> },
    /// A kept settings proposal's authorized note, decoded under its original key.
    DecodedSettingsNote { to: ReplyTo, body: Call },
    /// The protocol rendered a decided call's answer for its host.
    RenderedHostCall { to: ReplyTo, answer: jig_domain_core::SettledAnswer },
}
/// A keyed request owned by the root, or forwarded to the forge (client/engine.md).
/// A row made by the root, joining the child's trial to jig's next-run wait
/// (temper/docs/design/domain/trial.md, 4 and 6).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct TrialRow {
    pub account: u32,
    pub task: Option<u64>,
    pub took: Option<u32>,
    pub step: temper_engine_domain_trials::Step,
    pub state: temper_engine_domain_trials::State,
    pub run_wait: Option<jig_domain_core::documents::TaskRunWait>,
}

/// Trials: temper/docs/design/domain/trial.md, 6.
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub enum Application {
    Checkpoint,
    WriteWays(Box<WaysBatchRead>),
    AcceptOffer(forge::AcceptOffer),
    Attend(forge::Attend),
    StartWork(Box<StartWork>),
    StartChat(Box<StartChat>),
    StartTour { project: u32, name: Box<[u8]> },
    MoveWork { task: u64 },
    Tier(forge::TierActRequest),
    Follow { project: u32, follow: u32, act: forge::follows::FollowAct },
    Forge(forge::Ask),
    Try { account: u32, again: bool },
    Dismiss { what: forge::PersonFact },
    Looked { project: u32, act: forge::LookAct },
    SetDial { project: u32, position: forge::DialPosition },
    Overturn { project: u32, number: u32 },
    AddDevice(forge::AddDevice),
    LinkAccount(forge::LinkAccount),
    RemoveDevice { number: u32 },
    FileFinding(forge::FileFinding),
    HandFinding(forge::HandFinding),
    AnswerFinding(forge::AnswerFinding),
    TriageFinding(forge::TriageFinding),
}
pub use temper_engine_domain_ways::work::{
    OfferedWorkWay, StartChat, StartWork, WorkApproval, WorkFreshness, WorkLlm, WorkWays, WorkWaysState,
};

/// The family's terminal answer (client/forge/records.md).
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub enum ApplicationAnswer {
    Checkpoint(Result<Checkpointed, CheckpointWhy>),
    Work(forge::WorkOutcome),
    Tier(Result<(), forge::TierRefusal>),
    Follow(Option<Box<[u8]>>),
    Make(forge::MakeAnswer),
    Adopt(forge::ApplicationOutcome),
    WaysRefused { faults: Box<[Box<[u8]>]>, past: u32 },
    SetUp(forge::SetUpAnswer),
    RemoveForge(forge::RemoveAnswer),
    StartPlayground(forge::StartAnswer),
    EndPlayground(forge::EndAnswer),
    StartTour(forge::playground_story::TourStart),
    File(forge::FileAnswer),
    Connect(forge::ConnectAnswer),
    Install(forge::InstallAnswer),
    LinkAccount(forge::LinkAccountAnswer),
    Accept(forge::AcceptAnswer),
    Reachable(forge::ReachableAnswer),
    Try(TryAnswer),
    Dismiss(forge::DismissAnswer),
    Attend(forge::AttendAnswer),
    Looked(forge::LookedAnswer),
    SetDial(forge::SetDialAnswer),
    Overturn(forge::OverturnAnswer),
    Device(forge::DeviceAnswer),
    FileFinding(forge::FileFindingAnswer),
    HandFinding(forge::HandFindingAnswer),
    AnswerFinding(forge::AnswerFindingAnswer),
    TriageFinding(forge::TriageFindingAnswer),
}
/// The trial's terminal answer (temper/docs/design/domain/trial.md, 6).
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub enum TryAnswer {
    Tried,
    NotTheirs,
}
pub use temper_engine_domain_forge::APPROVALS_SUBJECT;

/// A person's trials document (temper/docs/design/domain/trial.md, 6).
pub const TRIALS_SUBJECT: u64 = temper_engine_domain_trials::TRIALS_SUBJECT;

/// Forge reads through party authorization (temper/docs/design/client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ForgeRead {
    Playground,
    Need {
        project: u32,
        task: u64,
    },
    Chats {
        project: Option<u32>,
    },
    Copy {
        task: u64,
    },
    Documents {
        task: u64,
        query: DocumentsRead,
    },
    CopyChanges {
        task: u64,
        query: CopyChangesQuery,
    },
    HandedFile {
        task: u64,
        number: u64,
        from: u32,
    },
    /// The service supplies rows after the root authorizes the read and counts held bytes.
    Limits {
        after: Option<Box<[u8]>>,
    },
    LimitHolds {
        after: Option<u64>,
    },
    Milestone {
        project: u32,
        task: u64,
    },
    Ways {
        project: u32,
    },
    WaysBatch(Box<WaysBatchRead>),
    History(forge::history::Query),
    Finding {
        project: u32,
        number: u32,
    },
    /// A view block, read in the project's scope (temper/docs/design/client/forge/records.md).
    View {
        project: u32,
        address: Box<[u8]>,
    },
    /// The owner's program-login environment (temper/docs/design/client/forge/records.md).
    ProgramEnvironment,
    /// The owner's read of what waits for the next start.
    /// The explicit value set in a retained revision.
    RevisionSetting {
        kind: u32,
        scope: u32,
        number: u32,
        revision: u32,
    },
    Setting {
        kind: u32,
        scope: u32,
        number: u32,
    },
    ProposalItems {
        key: u64,
    },
}
/// A client's uncommitted method (client/forge/records.md, 13).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysBatchRead {
    pub project: u32,
    pub offer: Box<[Box<[u8]>]>,
    pub default: Option<Box<[u8]>>,
    pub files: Box<[forge::DotTemperFile]>,
}

/// The drawing and judgement of a batch, with nothing retained by the read.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysBatchAnswer {
    pub ways: Box<[temper_engine_domain_ways::WayRow]>,
    pub faults: Box<[Box<[u8]>]>,
    pub past: u32,
    pub exits: Box<[forge::CopyExitView]>,
}

pub use temper_engine_domain_views::copy_changes::{
    CopyChangedFile, CopyChanges, CopyChangesQuery, CopyFileChange, CopyFileRename, CopyLineCounts, CopyLines,
    CopySince,
};
pub use temper_engine_domain_views::documents::{
    DocumentsCommit, DocumentsRead, DocumentsSummary, DocumentsVersion, DocumentsVersionsPage, LinkedDocument,
    TaskDetails,
};

/// The home revision holding the areas in force (client/forge/records.md, A project's ways).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HeldAreas {
    pub home: Box<[u8]>,
    pub revision: forge::ChecksRevision,
    pub names: Box<[Box<[u8]>]>,
}

/// A handed file's read from the store (temper/docs/design/domain/copies/files.md, 5.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HandedFileResult {
    Piece(HandedFilePiece),
    Dropped,
    Unknown,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HandedFilePiece {
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub from: u32,
    pub bytes: Box<[u8]>,
}

/// Typed forge read answers, encoded at the clients' boundary.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ForgeReadAnswer {
    Playground {
        row: Option<forge::Playground>,
        tours: Box<[forge::playground_story::TourProgress]>,
    },
    Chats(forge::Chats),
    Copy(Option<Box<forge::CopyView>>),
    TaskDetails(Box<TaskDetails>),
    DocumentsShow(Result<Box<DocumentsVersion>, Box<[u8]>>),
    DocumentsVersions(Result<Box<DocumentsVersionsPage>, Box<[u8]>>),
    CopyChanges(Result<Box<CopyChanges>, Box<[u8]>>),
    HandedFile(HandedFileResult),
    Limits {
        after: Option<Box<[u8]>>,
        held: u64,
    },
    LimitHolds {
        rows: Box<[forge::LimitHold]>,
        next: Option<u64>,
    },
    Milestone(Option<forge::MilestoneTotals>),
    Need(Box<temper_engine_domain_views::parts::NeedPart>),
    Ways(Box<WorkWays>),
    WaysBatch(Box<WaysBatchAnswer>),
    History(forge::history::Reply),
    /// Keep finding detail out of every journal delivery slot's inline size.
    Finding(Option<Box<forge::FindingAnswer>>),
    View(Box<temper_engine_domain_ways::View>),
    ProgramEnvironment,
    /// Keep the setting's payload out of every journal delivery slot's inline size.
    Setting {
        value: Option<Box<forge::settings::SizedValue>>,
        revision: Option<u32>,
        files: Box<[temper_engine_domain_ways::RepositoryFile]>,
        areas_from: Option<Box<HeldAreas>>,
        combine_from: Option<Box<temper_engine_domain_ways::HeldCombine>>,
        stock: Option<Box<forge::DotTemperRefusal>>,
        inactive: Box<[u32]>,
    },
    /// The proposal's items and whether an enforcing approval covers an owned Forgejo (domain/forge/change/questions.md, 2).
    ProposalItems {
        items: Box<[(forge::settings::SettingKey, forge::settings::Edit)]>,
        owned_approval: bool,
    },
}
#[derive(Hash, Debug)]
pub enum PartyInput {
    /// A visitor read (jig/docs/design/domain/people/public-reading.md, 5).
    PublicRead {
        reply: ReplyTo,
        read: core::PublicRead,
    },
    /// Resolve a sign-in through the people child for provider authorization.
    Whose {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    /// Renew one sign-in through the people child.
    Renew {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    /// The party's keyed act and the application setting values decoded at the edge.
    Act {
        act: Box<jig_domain_contract::ops::Act>,
        carrying: Option<core::Carrying>,
        models: Box<[Box<[u8]>]>,
        kinds: Box<[KindValue]>,
    },
    /// End one authenticated sign-in through the people child.
    SignOut {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    Application {
        scope: people::ApplicationScope,
        reply_to: ReplyTo,
        sign_in: u64,
        key: [u8; 16],
        digest: [u8; 32],
        request: Application,
        /// The number and digest of a value the request carried, already kept
        /// in the secrets' store (jig's `protocol/client/README.md`, 3).
        carried: Option<core::Carried>,
    },
    StartRecurring {
        project: u32,
        authority: tasks::Authority,
        template: tasks::RecurringTemplate,
    },
    /// A project's period begins, from outside the root (jig's
    /// `protocol/configuration.md`, 5).
    Period {
        project: u32,
        period: u64,
        budget: u64,
        next: Option<Wall>,
    },
    ProcedureStep {
        task: u64,
        step: u64,
        connector: u16,
        code: u32,
        decision: ProcedureStep,
    },
    SignedIn {
        /// Authenticated sign-in offered beside the printed link.
        held: Option<u64>,
        /// Cap on a new sign-in's expiry, handed to people unchanged.
        until: Option<Wall>,
        /// Web-issued right to this one sign-in reply, moved through people to a durable terminal.
        reply_to: ReplyTo,
        /// Protocol-authenticated forge/user key and display bytes, bounded by people
        /// `identity_bytes`.
        identity: people::Identity,
    },
    /// One unkeyed read on a live sign-in, answered after every preceding commit.
    Read {
        reply_to: ReplyTo,
        sign_in: u64,
        read: Box<core::reads::Read>,
    },
    /// The forge's typed read, answered after preceding commits (client/forge/served.md).
    ForgeRead {
        reply: ReplyTo,
        sign_in: u64,
        scope: people::ApplicationScope,
        query: ForgeRead,
    },
    /// Watch one subject's whole document on a live sign-in.
    /// A forge panel uses `Watched::Application` in its project's scope, the
    /// configured forge connector, and the change task's number as its token
    /// (domain/routing.md, 1; client/forge/served.md, 2). The core admits its project role.
    Watch {
        watcher: Token,
        sign_in: u64,
        subject: core::documents::Watched,
        window: core::documents::Window,
    },
    /// Follow a task's live run from the client's acknowledged turn and offset.
    WatchRun {
        watcher: Token,
        sign_in: u64,
        task: u64,
        turn: Option<views::TurnName>,
        offset: u32,
    },
    Unwatch {
        watcher: Token,
    },
    /// The protocol took a watch's held document.
    Delivered {
        watcher: Token,
    },
    /// The protocol took one provisional stream delivery.
    StreamDelivered {
        watcher: Token,
    },
}

/// Root to shell/worker/web. Commit and load requests each have one store
/// terminal; deliveries are notices or consume a `ReplyTo` (domain/root.md, 3
/// and 4). Every output crosses the journal door in its peer's vocabulary.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Request {
    /// Both limit-setting lists at this durable revision (configuration/limit-settings.md, 4).
    LimitSettingsCommitted {
        revision: u32,
        jig: Box<[jig_domain_core::settings::Override]>,
        temper: Box<[jig_domain_core::settings::Override]>,
    },
    ChoosePlace {
        request: Token,
        kind: forge::BoxKind,
        login: Box<[u8]>,
    },
    /// A making's copy mark has crossed the root (temper/docs/design/domain/forge/adoption.md, 9).
    MakingCopied {
        key: forge::MakingKey,
    },
    /// Playground routing (temper/docs/design/protocol/setup/playground.md).
    PlaygroundActs {
        request: Token,
        forge: u16,
    },
    ResetAct {
        key: [u8; 16],
        act: forge::ResetAct,
    },
    /// Forge runtime routing (temper/docs/design/protocol/forge/engine.md, 2 and 3).
    /// An owned forge row, boxed so small requests do not reserve row space.
    ForgeKept(Box<forge::ForgeRecord>),
    ForgeGone {
        forge: u16,
    },
    BoxGroup {
        forge: u16,
        kind: forge::BoxKind,
        request: Token,
    },
    BoxRemove {
        forge: u16,
    },
    /// A sent forge entry left without its outcome at the stop bound (domain/root-restart.md, 1.2).
    Unsettled(Unsettled),
    Bound {
        request: Token,
        answer: forge::BindAnswer,
    },
    /// Routed to the protocol layer's box link; nothing committed (domain/routing.md, 1).
    SetUp {
        forge: u16,
        request: Token,
        first: forge::SetUpFirst,
    },
    Connect {
        forge: u16,
        request: Token,
        how: forge::How,
        carried: jig_domain_core::Carried,
    },
    /// Run a Replace: Check on a connected Forgejo, Paste with the kept App id on GitHub
    /// (protocol/forge/engine.md, 2).
    Replace {
        forge: u16,
        request: Token,
        carried: jig_domain_core::Carried,
    },
    Manifest {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    AdoptAccess {
        forge: u16,
        request: Token,
        owner: Box<[u8]>,
        name: Box<[u8]>,
        expected: Option<::core::num::NonZeroU64>,
    },
    Reachable {
        forge: u16,
        request: Token,
        installation: Option<u64>,
        page: u32,
    },
    WelcomeRepository {
        forge: u16,
        request: Token,
        installation: u64,
        account: u64,
        login: Box<[u8]>,
    },
    Accept {
        forge: u16,
        request: Token,
        installation: ::core::num::NonZeroU64,
    },
    Install {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    LinkStart {
        forge: u16,
        person: u64,
        request: Token,
        client: Box<[u8]>,
        place: forge::Place,
    },
    LinkFinish {
        forge: u16,
        person: u64,
        request: Token,
        code: Box<[u8]>,
    },
    EraseCarried {
        number: u64,
    },
    /// Run the staged plan named by this token; credential values stay in routing.
    Setup {
        run: Token,
    },
    Store(StoreRequest),
    Worker(WorkerRequest),
    Party(PartyRequest),
    Forge {
        call: Token,
        repository: skein_forge::api::Repository,
        op: skein_forge::api::Op,
    },
    Account(
        /// Fixed-size accounts request/notice; token values are filled only by the protocol and
        /// never retained here.
        accounts::Request,
    ),
    /// The engine's start phase, or the opening of decisions.
    Start {
        phase: Option<jig_domain_core::start::Phase>,
    },
    /// The engine's first refusal, before the root releases Stop.
    StartRefused {
        phase: jig_domain_core::start::Phase,
        failure: jig_domain_core::start::Failure,
    },
    ToChild(Released),
    /// A forge input the drain does not decide, returned to its owner (jig's
    /// `domain/engine/restart.md`, 5).
    Busy(Box<forge::Event>),
    /// Tell workers after the word is durable and before closing their links (domain/root-restart.md, 1.2).
    Restarting {
        wait: skein_lib::Duration,
    },
    /// Lay the playground after draining this root.
    LayPlayground(Box<crate::Site>),
    /// Every commit before the drain is durable (jig's `domain/engine/restart.md`, 5).
    Drained,
    Stop,
}
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum StoreRequest {
    Checkpoint {
        token: Token,
    },
    /// Replace the names before the catalogue decision commits (jig jig/docs/design/domain/engine/settings-catalogue.md, 1).
    Catalogue {
        names: Box<[core::settings::ModelName]>,
    },
    Switch,
    Commit {
        /// Positive ordered commit number allocated by the journal, echoed by the store terminal;
        /// checked `u64` exhaustion stops admission.
        number: u64,
        /// Owned unique-key transaction, at most journal writes including its deployment header;
        /// applied atomically.
        writes: Box<[Write]>,
    },
    Load {
        /// Fresh generational load identity issued by root loads; store echoes it once through
        /// `Loaded` or `Unloaded`.
        owner: Token,
        /// Closed store-key family; every page key is checked for membership.
        range: Range,
        /// Exclusive cursor in this range, or its beginning.
        after: Option<Key>,
        /// Positive page demand, at most the configured load row bound.
        most: u32,
        /// Hard decoded-page byte limit, enforced before and after protocol decoding.
        bytes: u32,
    },
    /// Joined rows for a root-owned milestone part, answered by `PartLoaded`.
    PartRead {
        waiter: Token,
        range: Box<core::reads::Range>,
    },
    /// A held engine load after every preceding commit.
    Engine(engine_store::Out),
}
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum WorkerRequest {
    Settings(Box<[core::settings::WorkerSetting]>),
    Host(Box<HostRequest>),
    Deliver(Delivery),
}
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum PartyRequest {
    /// Replace the clients' catalogue before its decision commits (jig jig/docs/design/domain/engine/settings-catalogue.md, 1).
    Catalogue {
        models: Box<[core::settings::CatalogueModel]>,
    },
    /// A sign-in the core refused before any decision: a counter is
    /// exhausted, or the store is at its fill mark.
    SignInRefused {
        to: ReplyTo,
    },
    /// A watch refused before any durable decision.
    WatchRefused {
        watcher: Token,
        why: core::WatchRefusal,
    },
    /// A run's provisional suffix for one follower, with no commit.
    RunText {
        watcher: Token,
        turn: views::TurnName,
        from: u32,
        to: u32,
        text: Box<[u8]>,
        cut: bool,
        /// Text-only notices allocate no call, and other requests reserve no call space.
        call: Option<Box<views::Call>>,
        writing: Option<views::WritingCall>,
    },
    Deliver(Delivery),
}

/// A child continuation that has crossed its journal barrier. Its payload is
/// private; iterate may only return it as `Event::Released`.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Released(Delivery);

/// Inspect the continuation when the root takes it back.
#[must_use]
pub const fn released_delivery(released: &Released) -> &Delivery {
    &released.0
}

/// Take the continuation for dispatch in the engine root.
#[must_use]
pub fn take_released(released: Released) -> Delivery {
    released.0
}

/// Put an owner-produced held output in its destination envelope, by variant only.
#[must_use]
pub fn delivery_output(delivery: Delivery) -> Request {
    match delivery {
        delivery @ (Delivery::ProjectMade { .. }
        | Delivery::RoleActed { .. }
        | Delivery::ProjectReleased { .. }
        | Delivery::FindingsOwned { .. }
        | Delivery::ForgeCommitted { .. }
        | Delivery::MilestoneNext { .. }
        | Delivery::TakeForgeAdoption { .. }
        | Delivery::Hosting(_)
        | Delivery::Resume(_)
        | Delivery::EngineStore(
            engine_store::Out::Switch | engine_store::Out::Load { range: engine_store::Range::Start { .. }, .. },
        )
        | Delivery::Load { .. }) => Request::ToChild(Released(delivery)),
        delivery @ (Delivery::Host(_)
        | Delivery::AssignedJob { .. }
        | Delivery::Link { .. }
        | Delivery::ModelGiven { .. }
        | Delivery::Procedure { .. }
        | Delivery::Assigned { .. }
        | Delivery::Refuse { .. }
        | Delivery::PartBusy { .. }
        | Delivery::OutputBusy { .. }
        | Delivery::TurnBusy { .. }) => Request::Worker(WorkerRequest::Deliver(delivery)),
        delivery @ (Delivery::Push(_)
        | Delivery::Providers(..)
        | Delivery::WorkerFigures { .. }
        | Delivery::PlaygroundNote { .. }
        | Delivery::Forges { .. }
        | Delivery::Bases { .. }
        | Delivery::ForgeDocument { .. }
        | Delivery::Trials { .. }
        | Delivery::Ways { .. }
        | Delivery::Approvals { .. }
        | Delivery::Panel { .. }
        | Delivery::Application { .. }
        | Delivery::Public { .. }
        | Delivery::WebReply { .. }
        | Delivery::CarriedUnused { .. }
        | Delivery::ForgeRead { .. }
        | Delivery::Read { .. }
        | Delivery::Document { .. }
        | Delivery::WatchEnded { .. }
        | Delivery::SourceSignedOut { .. }
        | Delivery::Result { .. }) => Request::Party(PartyRequest::Deliver(delivery)),
        Delivery::PartLoad { waiter, range } => Request::Store(StoreRequest::PartRead { waiter, range }),
        Delivery::EngineStore(load) => Request::Store(StoreRequest::Engine(load)),
        Delivery::Restarting { wait } => Request::Restarting { wait },
        Delivery::LimitSettingsCommitted { revision, jig, temper } => {
            Request::LimitSettingsCommitted { revision, jig, temper }
        }
        Delivery::Drained => Request::Drained,
        Delivery::Bound { request, answer } => Request::Bound { request, answer },
        Delivery::ForgeCall { call, repository, op } => Request::Forge { call, repository, op },
    }
}

/// A forge write a settling stop left without its outcome (domain/root-restart.md, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unsettled {
    pub entry: u64,
    pub task: u64,
}

/// A failed run's volatile operator evidence (temper/docs/design/domain/worker/hosted-runs.md, 1.3).
/// It is neither a task result nor a fact, and is never journaled or shown to an LLM.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct RunDiagnostic {
    /// The task whose accepted answer failed.
    pub task: u64,
    /// The worker run token.
    pub run: u64,
    /// The fenced activation attempt.
    pub attempt: u64,
    /// The failure classification reported by the worker.
    pub failure: jig_domain_host::Failure,
    /// Worker-bounded evidence for the operator sink alone.
    pub detail: Box<[u8]>,
}

/// A refused assignment's volatile operator evidence (temper/docs/design/domain/worker/hosted-runs.md, 1.3).
/// It is neither a task result nor a fact, and is never journaled or shown to an LLM.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct RunRefusalDiagnostic {
    /// The task whose accepted assignment was refused.
    pub task: u64,
    /// The worker run token.
    pub run: u64,
    /// The fenced activation attempt.
    pub attempt: u64,
    /// The worker's typed refusal, including bounded start words for operators.
    pub reason: jig_domain_host::Refusal,
}

/// An accepted job's volatile operator evidence (temper/docs/design/domain/worker/jobs.md).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct JobDiagnostic {
    pub task: u64,
    pub run: u64,
    pub attempt: u64,
    pub kind: u32,
    pub ending: JobDiagnosticEnding,
}

/// Failed and refused job answers only; no result or work reaches the operator sink.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum JobDiagnosticEnding {
    Failed { failure: jig_domain_host::JobFailure, detail: Box<[u8]> },
    Refused(jig_domain_host::JobRefusal),
}

/// The store's cut and figures (temper/docs/design/protocol/checkpoints.md, 3).
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct Checkpointed {
    pub name: Box<[u8]>,
    pub store: u64,
    pub secrets: u64,
    pub linked: u32,
    pub copied: u32,
    pub bytes: u64,
    pub paused: u64,
    pub took: u64,
    pub held: u64,
    pub removed: u32,
    pub skipped: u32,
}
/// Refusals a serving engine meets, plus deployment ownership (protocol/checkpoints.md, 3).
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub enum CheckpointWhy {
    NotOwner,
    InProgress,
    Unavailable,
    Files,
    Unrecognized { path: Box<str> },
    Vanished { path: Box<str> },
    Failed { path: Box<str>, error: Box<str> },
}
