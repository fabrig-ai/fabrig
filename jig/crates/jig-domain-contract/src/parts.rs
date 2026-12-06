//! References to connector-owned values (jig/docs/design/domain/connectors.md, 2).

use alloc::boxed::Box;
use skein_lib::{List, ReplyTo, Time, Token, Wall, Writer};

mod lines;
pub use lines::{
    Bound, BudgetLine, Chip, ChipDetails, ChipObservation, ChipWork, ConversationRead, Count, Dependency, Ending,
    EscalationState, ExecutorKind, HoldPhaseLine, Nearest, OrdinaryDelegates, PhaseCounts, PhaseLine, PlacedLine,
    PriorPhase, ResourceLine, ResultValue, TaskLine, Text, Wait, WaitDeferral, WaitsOn,
};

use crate::ops::party::Proposer;
use crate::requests::ApplicationScope;
use crate::{effects, ops, resources};

/// Connector-owned value's kind, carried only as a reference.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartKind {
    /// A named resource or its state.
    Resource,
    /// A counted resource pool.
    Pool,
    /// A task's connector result.
    Result,
    /// A procedure's panel or kind.
    Procedure,
    /// A proposed effect's description.
    Effect,
    /// An existing connector-owned outbox entry.
    Outbox,
    /// The connector's account of drift or a failed effect for the numbered held task.
    Hold,
}

/// The core's key for a connector-owned part; keys are never shortened.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PartKey {
    /// Literal resource path segments.
    Path(List<Box<[u8]>>),
    /// A numbered kind, resource, task or proposal.
    Number(u64),
}

/// A reference to application data; no application value is copied.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Part {
    pub connector: u16,
    pub kind: PartKind,
    pub key: PartKey,
}

/// An application's record and the internal task numbers it names.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PublicApplication {
    pub tasks: Box<[u64]>,
    pub record: Box<[u8]>,
}

/// The bounded slice requested by a watch or read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Window {
    pub rows: u32,
    pub after: Option<Cursor>,
}

/// Continuation position in a subject's stable numbered list.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Cursor {
    /// A task or goal number in the subject's ordered list.
    Number { number: u64 },
    /// Exact identity of one inbox row; number families may overlap.
    Inbox { task: u64, object: InboxObject, at: Option<Wall> },
}

/// The object one inbox row opens; its own document carries content and acts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum InboxObject {
    Question { message: u64 },
    Proposal { proposer: Proposer, number: u64 },
    Escalation { revision: u64 },
    PersonTask,
    Reply { message: u64 },
    Result { position: u64 },
    Words { message: u64 },
}

/// Why a watch ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum End {
    /// Its watcher left.
    Unwatched,
    /// Its subject left the engine.
    Gone,
    /// Its party may no longer see the subject.
    NotAllowed,
    /// Its party signed out.
    SignedOut,
    /// Its parent is stopping.
    Stopping,
}

/// The parent's result of making a document; its content stays with the parent.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Made {
    /// A whole bounded document is ready.
    Ready,
    /// No visible document remains.
    Gone { why: End },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PartAsk {
    pub owner: u16,
    pub kind: u32,
    pub version: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartFailure {
    Busy,
    TooLarge,
    Unreadable,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RowPart {
    Made(Box<[u8]>),
    Unknown,
    Failed(PartFailure),
    Nothing,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum MadePart {
    Made(Box<[u8]>),
    Failed(PartFailure),
    Nothing,
}

/// A current hold, with its own wall rather than the task's last change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskHold {
    pub why: ops::Hold,
    pub since: Wall,
}

/// A live goal in the row's project, with its current hold and live closer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LiveGoal {
    pub task: u64,
    pub hold: Option<TaskHold>,
    /// The goal's closer, only while live in the same project.
    pub closer: Option<u64>,
}

/// A task in a requester chain or among direct delegates.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RelatedTask {
    pub number: u64,
    pub title: Text,
    pub name: Option<Box<[u8]>>,
    pub executor: ops::Executor,
    pub tracked: Option<u32>,
    /// Whether the task is in the Waiting phase.
    pub waiting: bool,
    /// Whether this was made as an application delegate. False for summaries,
    /// which do not retain the flag.
    pub application_delegate: bool,
    pub hold: Option<TaskHold>,
    pub ended_at: Option<Wall>,
    pub status: Option<ops::Status>,
}

/// Counts kept independently of the retained delegate records.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndedCounts {
    pub done: u32,
    pub failed: u32,
    /// Absent once the owner has shrunk to a summary.
    pub cancelled: Option<u32>,
}

/// How many of a gathering's delegates a parts ask can show as task lines.
pub const DELEGATE_LINES: usize = 16;

/// A question need's sender, distinct from the task the need links to
/// (jig/docs/design/domain/engine/views.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionNeed {
    pub message: u64,
    pub sender: RelatedTask,
    /// Nearest requester first, stopping outside the project's live tasks.
    pub requester_chain: List<RelatedTask>,
}

/// The in-process facts alongside a task line. They are not in the client line
/// (jig/docs/design/domain/engine/peers.md, 5.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskFacts {
    pub task: u64,
    /// A live work root's origin words, only for the accepting party. The source's
    /// current title takes precedence over the start snapshot title.
    pub work_origin_title: Option<Box<[u8]>>,
    /// Absent if the owner left memory while its live line was waiting on history.
    pub root: Option<u64>,
    pub executor: ops::Executor,
    pub hold: Option<TaskHold>,
    /// Nonempty account or wait words, verbatim from the current hold.
    pub hold_words: Option<Box<[u8]>>,
    pub requester_name: Option<Box<[u8]>>,
    /// Nearest requester first, within the visible project.
    pub requester_chain: List<RelatedTask>,
    /// Set only for a question need with a live sender in the project.
    pub question: Option<Box<QuestionNeed>>,
    /// Kept ancestry, even where retention left no words for an ancestor.
    pub requester_numbers: Box<[u64]>,
    /// Placement, which may name a goal no longer live.
    pub goal: Option<u64>,
    /// Facts only when the nearest goal is live in this project.
    pub live_goal: Option<LiveGoal>,
    pub milestone: Option<u64>,
    pub concluded_at: Option<Wall>,
    /// Exact waiting-on task numbers in engine order, independent of the visible line limit.
    pub pending: Box<[u64]>,
    /// Live delegates in tracked order (number breaks ties), then retained
    /// ended delegates in decreasing end wall (number breaks ties).
    pub delegates: List<RelatedTask>,
    /// In a gathering's parts ask only: renderable lines for the first
    /// `DELEGATE_LINES` entries of `delegates`, in that order.
    pub delegate_lines: List<TaskLine>,
    /// The retained ended delegate load was incomplete or not asked for.
    pub delegates_cut: bool,
    pub live_delegates: u32,
    pub ended: EndedCounts,
    /// Owner expense including posted descendant spend and live direct delegates.
    pub spent: u64,
    /// Current descendants and their holds, in requester order, for subtree attention.
    pub descendants: List<Descendant>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Descendant {
    pub task: u64,
    pub hold: Option<TaskHold>,
    /// Absent when the current hold has no waiting holder or rejection.
    pub decision: Option<HoldDecision>,
    /// The descendant's own nearest goal, not necessarily the selected row's.
    pub live_goal: Option<LiveGoal>,
}

/// The decision on a descendant's current hold, without identities outside the project's tasks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoldDecision {
    /// Awaiting a live task in the same project.
    Task(u64),
    /// Awaiting a holder other than a live task in the same project.
    OutsideProject,
    /// Decided to leave the task held.
    Rejected,
}

/// Row-major request; each row's kinds retain the query's order.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PartsAsk {
    pub token: Token,
    pub party: u64,
    pub kinds: List<PartAsk>,
    pub rows: List<TaskLine>,
    /// One entry per row, in the same order.
    pub facts: List<TaskFacts>,
}

/// The charter's workspace permissions. An application job has no charter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WorkspacePolicy {
    pub tools: ops::Tools,
    pub inspect: bool,
    pub modify: bool,
    pub shell: bool,
}

/// The context of a run's brief and workspace (jig/docs/design/domain/engine/preparation.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Preparation {
    pub task: u64,
    pub project: u32,
    /// A task requester is the task's parent.
    pub requester: ops::Party,
    pub root: u64,
    pub attempt: u64,
    pub executor: ops::Executor,
    pub workspace_policy: Option<WorkspacePolicy>,
    /// Run-wide preflight; it does not admit any particular write.
    pub write_verdict: effects::Answer,
    pub spec: ops::Spec,
    pub saved: Box<[resources::SavedResource]>,
    /// The charter's documents with slots, in charter order.
    pub documents: Box<[Document]>,
    /// The core's sections, in brief order.
    pub core: Box<[Claim]>,
    /// Slots left beside the core's and documents' sections.
    pub slots: u32,
    pub budget: u32,
}

/// The workspace a connector plans, held until taken or dropped.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Workspace {
    None,
    Items(Items),
    Unprepared,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Items {
    /// Unique among the parts the connector holds for this task.
    pub token: Token,
    /// Most bytes handed over for the assignment.
    pub size: u32,
    pub writes: Box<[effects::Write]>,
    /// Writes the run can go without, in this connector's preferred order.
    pub optional: Box<[OptionalWrite]>,
    pub holds: Box<[resources::Name]>,
    pub credentials: Box<[u32]>,
    /// Number of workspace directories eligible to supply a guide.
    pub guide_limit: u32,
}

/// One skippable write. Its writer slot is taken only if the write is kept.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct OptionalWrite {
    pub write: effects::Write,
    pub hold: Option<resources::Name>,
}

/// A workspace kept at its connector.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PartRef {
    pub connector: u16,
    pub part: Token,
    pub size: u32,
}

/// One core section's claim on the brief budget.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Claim {
    pub size: u32,
    pub limit: u32,
    pub priority: u16,
    pub required: bool,
}

/// A charter's document (domain/engine/settings.md, 9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Document {
    pub connector: u16,
    /// The resource name, within the authority's pattern bounds.
    pub name: effects::Name,
    /// A bounded nonempty path.
    pub path: Box<[u8]>,
    /// A bounded nonempty heading when present.
    pub heading: Option<Box<[u8]>>,
}

/// A section a connector offers to hold for the brief.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Section {
    /// Unique among the parts this connector holds for this task.
    pub token: Token,
    /// The connector's section kind, carried through to the assignment.
    pub kind: u16,
    /// The section's fixed name in a failure.
    pub name: &'static [u8],
    /// Expected size of the gathered section, or zero if unknown.
    pub size: u32,
    pub limit: u32,
    /// Lower priorities keep room first.
    pub priority: u16,
    pub required: bool,
    /// Index into `Preparation::documents` for a document section.
    pub document: Option<u16>,
}

/// How a brief's failure counts (domain/engine/briefs.md, 1.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fate {
    /// Nothing is wrong but room: the task pauses, no try spent.
    Capacity,
    /// Counted in the tasks child's transient class.
    Transient,
    /// Counted in the tasks child's infrastructure class.
    Infrastructure,
    /// Counted in the tasks child's permanent class.
    Permanent,
}

/// Why a section or a brief could not be prepared, in fixed words (domain/engine/briefs.md, 1.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Failure {
    pub fate: Fate,
    /// The section's name, or `b"brief"`.
    pub section: &'static [u8],
    pub words: Box<[u8]>,
}

impl Failure {
    /// `SECTION: WORDS`; whoever keeps it holds it to its own bound.
    #[must_use]
    pub fn reason(&self) -> Box<[u8]> {
        let size = self.section.len().saturating_add(b": ".len()).saturating_add(self.words.len());
        let mut writer = Writer::new(size);
        writer.put(self.section).expect("measured section name");
        writer.put(b": ").expect("measured separator");
        writer.put(&self.words).expect("measured failure words");
        writer.finish()
    }
}

/// A charter document section's priority (domain/engine/settings.md, 9).
pub const DOCUMENT_PRIORITY: u16 = 5;

/// Display identity of a person counted by a connector in a project's document.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Signer {
    pub project: u32,
    pub person: u64,
    pub login: Box<[u8]>,
    pub name: Box<[u8]>,
}

/// What the engine asks of a document and parts connector.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Judgement: make the party's document, answered by `Up::Made`.
    Document {
        watcher: Token,
        scope: ApplicationScope,
        subject: Token,
        party: u64,
        window: Window,
        /// Project rosters the watcher belongs to, within the document's scope.
        rosters: Box<[crate::settings::Roster]>,
        /// This connector's counted people in those projects, including former members.
        signers: Box<[Signer]>,
    },
    /// Notification: drop the subject's binding; no answer.
    DropDocument { subject: Token },
    /// Notification: answer the party's read with the connector's own held output, not an `Up`.
    Read { reply: ReplyTo, scope: ApplicationScope, read: Token, party: u64, window: Window },
    /// Judgement: make application parts for task lines, answered by `Up::Lines`.
    Lines(PartsAsk),
    /// Judgement: make a public document, answered by `Up::Public`.
    Public {
        reply: ReplyTo,
        kind: u16,
        version: u16,
        project: u32,
        task: Option<u64>,
        public: Box<[u64]>,
        /// The admitted goal for each task in `public`, in the same order.
        goals: Box<[u64]>,
    },
    /// Plan this connector's sections and workspace, answered by `Up::Planned`.
    Plan(Box<Preparation>),
    /// Forget a plan still being made; no answer.
    Abandon { task: u64 },
    /// Gather a section by the deadline, answered by `Up::Sized` or `Up::Failed`.
    Gather { task: u64, section: Token, budget: u32, deadline: Time },
    /// Cut a held section, answered by `Up::Sized` or `Up::Failed`.
    Cut { task: u64, section: Token, size: u32 },
    /// Judgement: take what the workspace holds, answered by `Up::Claim`.
    Claim {
        request: Token,
        task: u64,
        attempt: u64,
        part: Token,
        requester: ops::Party,
        executor: ops::Executor,
        /// Which optional writes to take, in the workspace plan's order.
        optional: Box<[bool]>,
    },
    /// Notification: record the claimed attempt as writer of the workspace.
    Claimed {
        task: u64,
        attempt: u64,
        part: Token,
        requester: ops::Party,
        executor: ops::Executor,
        /// Which optional writes were taken, in the workspace plan's order.
        optional: Box<[bool]>,
    },
    /// Release a section or workspace, planned or held; no answer.
    Drop { task: u64, part: Token },
}

/// A parts connector's answers and change marks.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// The document was made, or no visible document remains.
    Made {
        watcher: Token,
        outcome: Made,
    },
    /// Row-major parts, each row in the ask's kind order.
    Lines {
        token: Token,
        parts: List<MadePart>,
    },
    /// Unasked: the loads that refused parts busy have room again.
    Freed,
    /// A public document, if available.
    Public {
        reply: ReplyTo,
        answer: Option<PublicApplication>,
    },
    /// Unasked: the tasks whose parts changed.
    Marked {
        tasks: List<u64>,
    },
    /// Unasked: replace the people counted in this project, or clear them when empty. No answer.
    Signers {
        project: u32,
        persons: Box<[u64]>,
    },
    Planned {
        task: u64,
        sections: Box<[Section]>,
        workspace: Workspace,
    },
    Claim {
        request: Token,
        part: Token,
        taken: bool,
    },
    /// A section has been gathered or cut and is held at this size.
    Sized {
        task: u64,
        section: Token,
        size: u32,
    },
    Failed {
        task: u64,
        section: Token,
        failure: Failure,
    },
}
