//! Read pages and the owner-keyed store transport (`client/domain/contract/reads.md`, section 1).
//! Cursors name a query and an owner key. The client only echoes them.
use crate::{
    CoreRecord, Key, OutputProcess, OutputRecord, Record,
    documents::{self, Document, Proposer},
    waits::{AtBound, Bound, Wait, WaitKind},
};
use alloc::boxed::Box;
use core::mem::{size_of, size_of_val};
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{List, ReplyTo, Wall, length::len_u64};

/// Which inbox group the page selects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Group {
    /// Objects awaiting the party, oldest first.
    Needs,
    /// Unread outcomes and replies, newest first.
    Updates,
    /// Pending proposals, oldest first.
    Proposals,
    /// Pending escalations, oldest first.
    Escalations,
    /// Unanswered questions, oldest first.
    Questions,
    /// Words held for this person.
    Words,
    /// Active person tasks, oldest first.
    PersonTasks,
    /// Unread results, newest first.
    Results,
    /// Unread chat replies, newest first.
    Replies,
}
impl Group {
    #[must_use]
    pub fn updates(self) -> bool {
        match self {
            Self::Updates | Self::Results | Self::Replies => true,
            Self::Needs | Self::Proposals | Self::Escalations | Self::Questions | Self::PersonTasks | Self::Words => {
                false
            }
        }
    }

    #[must_use]
    pub fn includes(self, object: documents::InboxObject) -> bool {
        match object {
            documents::InboxObject::Proposal { .. } => {
                self == Self::Needs || self == Self::Proposals || self == Self::Updates
            }
            documents::InboxObject::Escalation { .. } => self == Self::Needs || self == Self::Escalations,
            documents::InboxObject::Words { .. } => self == Self::Needs || self == Self::Words,
            documents::InboxObject::Question { .. } => self == Self::Needs || self == Self::Questions,
            documents::InboxObject::PersonTask => self == Self::Needs || self == Self::PersonTasks,
            documents::InboxObject::Result { .. } => self == Self::Updates || self == Self::Results,
            documents::InboxObject::Reply { .. } => self == Self::Updates || self == Self::Replies,
        }
    }
}
/// Optional filters on the party's cross-project inbox.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Filter {
    pub project: Option<u32>,
    pub goal: Option<u64>,
}
/// Identity of a store query, independent of its continuation.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Scope {
    Timeline {
        task: u64,
    },
    /// Ended task records in key order for whole-task erasure (jig/docs/design/protocol/store/growth.md, 1.1;
    /// jig/docs/design/domain/people/acts.md, 2).
    EndedTasks,
    /// Summary-only deletion sweep (protocol/store/growth.md, 1.1).
    TaskSummaries,
    /// Due stage prefix (protocol/store/retention.md, 4–5).
    Retention {
        stage: tasks::RetentionStage,
        through: Wall,
    },
    /// Unjoined internal point reads, held behind preceding decisions.
    ErasureKeys {
        keys: Box<[Key]>,
    },
    /// Bounded fallback for the decision and update of a missing decided proposal.
    ProposalRemains {
        proposal: u64,
    },
    /// Only ranges keyed by this task (protocol/store/retention.md, 6.2).
    TaskOwnRows {
        task: u64,
    },
    /// History, attempts, holds, activity, terminals, decisions, ended reads and the
    /// party proposal and update rows whose task link names this owner
    /// (jig/docs/design/protocol/store/growth.md, 1.1; jig/docs/design/domain/people/acts.md, 2).
    TaskRows {
        task: u64,
    },
    /// Dense inclusive revision interval; held newest and tag-9 predecessors.
    SettingsHistory {
        first: u32,
        last: u32,
        newest: u32,
        whole: bool,
    },
    /// A task query's live group and its indexed ended group.
    Tasks {
        query: documents::TaskQuery,
    },
    /// Source text from a live or retained task, in bounded byte chunks.
    TaskText {
        task: u64,
        field: super::TaskTextField,
        from: u64,
    },
    /// One retained task.
    Task {
        task: u64,
    },
    /// One immutable proposal and its final routing.
    Proposal {
        proposer: Proposer,
        proposal: u64,
    },
    /// Latest kept decision for one escalation.
    Escalation {
        task: u64,
    },
    /// Original question and any retained answer.
    Question {
        task: u64,
        message: u64,
    },
    /// One retained person task.
    PersonTask {
        task: u64,
    },
    /// One retained result.
    Result {
        task: u64,
    },
    /// Exact outward activity named by an inbox reply.
    Reply {
        task: u64,
        activity: u64,
    },
    /// An immutable opaque turn archive.
    Turn {
        task: u64,
        attempt: u64,
        turn: u32,
    },
    /// Ended direct delegates in task-key order.
    EndedDelegates {
        task: u64,
    },
    /// Semantic changes, attempts and holds in owner-key order.
    History {
        task: u64,
        subtree: bool,
    },
    /// Immutable task activity, newest position first.
    Activity {
        task: u64,
    },
    /// One filtered inbox group in its semantic order.
    Inbox {
        group: Group,
        filter: Filter,
    },
    /// Goal-scoped notes selected by their owning project, without bodies.
    Notes {
        project: u32,
    },
    /// Exact notes owner scope and optional byte substring of its descriptions.
    ScopedNotes {
        scope: notes::Scope,
        description: Option<Box<[u8]>>,
    },
    /// Ended period ledgers; project zero selects the deployment's projects.
    Spend {
        project: u32,
    },
}
/// Owner key in this query's store order. Inbox indices preserve exact identity
/// and wall ordering across projects without a second live cache.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Position {
    Timeline(TimelinePosition),
    /// An owner's physical record key.
    Owner(Key),
    /// A virtual owner index for an exact inbox object.
    Inbox {
        at: Option<Wall>,
        task: u64,
        object: documents::InboxObject,
        key: Key,
    },
}
/// Opaque continuation of this exact query.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Cursor {
    /// Remaining live rows, before entering the store range.
    Live { scope: Scope, after: documents::Cursor, store_after: Option<Position> },
    /// Exclusive owner key; `None` starts the stored portion after live rows.
    Store { scope: Scope, after: Option<Position> },
    /// Exclusive position in one live waits read, with its original time and filters.
    Waits { query: WaitQuery, now: Wall, after: WaitPosition },
    /// Past this process, by attempt then process.
    Processes { task: u64, attempt: u64, process: u32 },
    /// An offset in the task's output log, within this process's records.
    Output { task: u64, attempt: u64, process: u32, at: u64 },
}
/// Which side of an activity line to read (client/domain/contract/reads.md, section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Earlier,
    Later,
}
/// The authority under which a run reads (domain/operations.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Standing {
    Itself,
    Requester,
}

/// A sign-in, the application acting for a numbered party, or an admitted run call.
#[derive(Hash, Debug, PartialEq, Eq)]
pub enum Reader {
    Party { reply: ReplyTo, sign_in: u64 },
    Application { reply: ReplyTo, party: u64 },
    Run { to: ReplyTo, key: crate::CallKey, standing: Standing },
}

/// Rendering route of an immediate run read. A missing value still needs its tool's words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunReadKind {
    RelatedTaskText,
    Models,
    Settings,
    Proposal,
    Requester,
}

/// One document or bounded page, without a request key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "the read carries two independent inline owner cursors, priced in the read bounds"
)]
pub enum Read {
    Timeline {
        task: u64,
        after: Option<TimelinePosition>,
    },
    /// Retained live text's position, read only by an application for a party.
    RunText {
        task: u64,
    },
    /// A run's related task, with the room its application gives the answer.
    RelatedTaskText {
        task: u64,
        field: super::TaskTextField,
        from: u64,
        room: u32,
    },
    /// A page of the calling run's models beyond the named, from a catalogue number.
    Models {
        from: u32,
        room: u32,
    },
    /// A run's recorded recall by name or description.
    Recall {
        by: notes::Recall,
        page: u32,
    },
    Settings,
    Setting {
        setting: crate::settings::Setting,
        revision: u32,
        proposal: Option<(Proposer, u64)>,
        project: Option<u32>,
    },
    Revision {
        number: u32,
    },
    /// Project-scoped settings metadata, requested in process by an application for a party.
    RevisionMetadata {
        project: u32,
        number: u32,
    },
    /// Project-scoped settings proposal, requested in process by an application for a party.
    ProjectProposal {
        project: u32,
        proposer: Proposer,
        number: u64,
    },
    Revisions {
        before: Option<u32>,
    },
    /// A task query's independent live and ended groups.
    Tasks {
        query: documents::TaskQuery,
        live: Option<Cursor>,
        ended: Option<Cursor>,
    },
    /// A project's live wait records, without store work.
    Waits {
        query: WaitQuery,
        after: Option<Cursor>,
    },
    /// A connector-owned document within the client's stated role scope.
    Application {
        scope: jig_domain_people::ApplicationScope,
        connector: u16,
        read: skein_lib::Token,
        window: documents::Window,
    },
    /// The authenticated party's frame.
    Frame,
    /// Source words with an explicit continuation byte offset.
    TaskText {
        task: u64,
        field: super::TaskTextField,
        from: u64,
    },
    /// A task overview, live or ended.
    Task {
        task: u64,
    },
    /// An immutable proposal.
    Proposal {
        proposer: Proposer,
        proposal: u64,
    },
    /// A held task and its kept decision.
    Escalation {
        task: u64,
    },
    /// Whole original question and any kept answer.
    Question {
        task: u64,
        message: u64,
    },
    /// One words message held for this person.
    Words {
        task: u64,
        message: u64,
    },
    /// A person form, live or ended.
    PersonTask {
        task: u64,
    },
    /// One result.
    Result {
        task: u64,
    },
    /// Whole outward words at the exact child activity key.
    Reply {
        task: u64,
        activity: u64,
    },
    /// One committed opaque turn.
    Turn {
        task: u64,
        attempt: u64,
        turn: u32,
    },
    /// Ended direct delegates.
    EndedDelegates {
        task: u64,
        from: Option<Cursor>,
    },
    /// Task or subtree history.
    History {
        task: u64,
        subtree: bool,
        from: Option<Cursor>,
    },
    /// Activity from its end, in decreasing committed position.
    Activity {
        task: u64,
        before: Option<Cursor>,
    },
    /// The page next to a line of a task's activity, that line left out (client/domain/contract/reads.md, section 1).
    ActivityBeside {
        task: u64,
        position: u64,
        side: Side,
    },
    /// One filtered inbox group.
    Inbox {
        group: Group,
        filter: Filter,
        from: Option<Cursor>,
    },
    /// A project's current resources, policy and funding.
    Project {
        project: u32,
    },
    /// Goal-scoped project notes from their owning child's rows, without bodies.
    Notes {
        project: u32,
        from: Option<Cursor>,
    },
    /// Notes in one exact owner scope, optionally searched by description.
    ScopedNotes {
        scope: notes::Scope,
        description: Option<Box<[u8]>>,
        from: Option<Cursor>,
    },
    /// Ended period spending; project zero selects the deployment's projects.
    Spend {
        project: u32,
        from: Option<Cursor>,
    },
    /// Deployment state.
    Deployment,
    /// A task's processes (client/domain/contract/output.md, 3).
    Processes {
        task: u64,
        after: Option<Cursor>,
    },
    /// A page of one process's output (client/domain/contract/output.md, 4).
    Output {
        task: u64,
        attempt: u64,
        process: u32,
        from: OutputFrom,
    },
}

/// Where a page of output starts (client/domain/contract/output.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum OutputFrom {
    Start,
    End,
    After(Cursor),
    Before(Cursor),
}

/// One store request. The transport selects the owner's range, never a cache.
/// `after` is exclusive in the stated order. Ended rows carry their owner
/// and bounded durable requester ancestry for visibility and subtree checks.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Range {
    pub party: u64,
    pub scope: Scope,
    pub after: Option<Position>,
    pub backwards: bool,
    pub rows: u32,
    pub bytes: u64,
}
/// A raw owner row with the facts needed to authenticate it without restoration.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Row {
    pub value: Record,
    pub owner: Option<Box<tasks::TaskRecord>>,
    /// Ended-index fallback only, when retention left no record (protocol/store/retention.md, 7).
    pub summary: Option<Box<tasks::TaskSummary>>,
    /// Requester ancestors nearest first, copied from durable task records.
    pub ancestors: Box<[u64]>,
    /// Related immutable evidence, such as a decision or answered question.
    pub related: Option<Record>,
    /// A page turn whose bytes could not be carried (protocol/store/loads.md, 3).
    pub unjoined: Option<UnjoinedTurn>,
    /// The ended read position joined for this ended conversation's requester party.
    pub ended_read: Option<u64>,
    /// Existing ancestor, dependency and ended-subtree rows requested by this query.
    pub linked: Box<[Box<tasks::TaskRecord>]>,
    /// The selected reference when an owner row has several waiting objects.
    pub inbox: Option<documents::Cursor>,
}
impl Row {
    /// Complete ownership of this transport row and its requested evidence.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        row_bytes(self)
    }
}
/// A selected frame could not be supplied; visibility is checked before its reason leaves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TurnFailure {
    /// Size charged past the read budget: opaque bytes without frame machines,
    /// or a complete frame when frame machines are configured (protocol/store/transcripts.md 6).
    TooLarge { bytes: u64 },
    /// The frame could not be read whole.
    Malformed,
}
impl TurnFailure {
    /// Complete ownership of a failure carrier and its durable task owner.
    #[must_use]
    pub fn owned_bytes(owner: &tasks::TaskRecord) -> Option<u64> {
        u64::try_from(size_of::<crate::engine::store::Answer>()).ok()?.checked_add(tasks::task_bytes(owner)?)
    }
}
/// An ended object's document and its durable ending facts.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Ended {
    pub value: EndedValue,
    pub at: Option<Wall>,
    pub by: Option<tasks::Party>,
}
/// Typed retained values, made by the same owners as live documents.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum EndedValue {
    /// Full ended task overview and retained outcome.
    Task { document: Box<documents::Task>, result: Box<documents::ResultDoc> },
    /// Immutable task proposal and final routing state.
    Proposal(documents::ProposalHistory),
    /// Retained party action; the history's proposer is the party's number.
    PartyProposal(documents::ProposalHistory),
    /// A retained person-origin proposal and its first decision evidence.
    PersonProposal { proposal: Box<tasks::PersonProposal>, decision: Option<crate::ProposalDecisionRecord> },
    /// Kept escalation decision, its task and prior lifecycle story.
    Escalation {
        task: Box<documents::Task>,
        decision: crate::EscalationDecisionRecord,
        hold: Option<documents::HoldLine>,
    },
    /// Original question and any retained answer or task ending.
    Question {
        question: documents::Question,
        answer: Option<tasks::ActivityLine>,
        ending: Option<Box<documents::ResultDoc>>,
    },
    /// Retained person form and its outcome.
    PersonTask { document: Box<documents::PersonTask>, result: Box<documents::ResultDoc> },
    /// Whole outward words retained by their producing task.
    Reply(tasks::Word),
    /// Immutable opaque transcript bytes, not decoded by the core.
    Turn(crate::TurnRecord),
    /// A turn carried to a party other than its task's requester, projected before it leaves
    /// (domain/engine/briefs.md, 2.1).
    WithheldTurn(crate::TurnRecord),
}
/// A transcript frame not carried beside its activity line (protocol/store/loads.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum UnjoinedTurn {
    TooLarge { task: u64, attempt: u64, turn: u32, spent: u64, read: Option<u64>, at: Wall, bytes: u64 },
    Unread { task: u64, attempt: u64, turn: u32 },
}
/// The turn supplied within an activity page's bounds (protocol/store/loads.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PageTurn {
    Carried(crate::TurnRecord),
    /// A turn carried to a party other than its task's requester, projected before it leaves
    /// (domain/engine/briefs.md, 2.1).
    Withheld(crate::TurnRecord),
    TooLarge {
        spent: u64,
        read: Option<u64>,
        at: Wall,
        bytes: u64,
    },
    Unread,
}
/// One semantic row of a read page.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PageRow {
    /// The common task line.
    Line(Box<documents::TaskLine>),
    /// An ended delegate's status and outcome.
    EndedDelegate(documents::EndedDelegate),
    /// A semantic task change.
    History(documents::HistoryLine),
    /// A lifecycle transition.
    Attempt(documents::AttemptLine),
    Hold(documents::HoldLine),
    /// Whole original words, run boundaries and exact archive references.
    Activity {
        line: tasks::ActivityLine,
        turn: Option<PageTurn>,
    },
    /// One waiting object or unread update.
    Inbox(documents::InboxEntry),
    /// One loaded note.
    Note(documents::Note),
    /// Ended period accounting, never inferred from live roots.
    Spend(tasks::FundingRecord),
}
/// One bounded list page; no continuation means the range ended.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Page {
    pub rows: List<PageRow>,
    /// Conversation prefix continuation; other scopes supply none.
    pub before: Option<Cursor>,
    pub next: Option<Cursor>,
    pub cut: bool,
    /// Complete original membership contexts for Inbox rows only, when supplied.
    pub inbox_selection: Option<List<documents::InboxSelection>>,
}
/// A task's processes in attempt and process order (client/domain/contract/output.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcessPage {
    pub processes: List<OutputProcess>,
    pub after: Option<Cursor>,
    pub gone: bool,
}

/// One process's records (client/domain/contract/output.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OutputPage {
    pub process: OutputProcess,
    /// In stream order, whichever way the page was read.
    pub records: List<OutputRecord>,
    /// None where `records` holds the process's begin.
    pub before: Option<Cursor>,
    pub after: Cursor,
}

/// One task query's two independently continued groups (domain/engine/views.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskPage {
    pub live: List<documents::TaskLine>,
    pub live_next: Option<Cursor>,
    pub ended_mark: u64,
    pub ended: EndedGroup,
}
/// The identity of a project's live waits read, independent of its continuation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WaitQuery {
    pub project: u32,
    pub kind: Option<WaitKind>,
    pub party: Option<u64>,
    pub due: Option<u64>,
}

/// Order a wait by its bound group, then by the bound in that group.
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Hash, Debug)]
pub enum WaitPlace {
    Overdue { at: Wall },
    Bounded { at: Wall },
    Unbounded,
}

/// Exclusive key in a project's ordered waits (client/domain/contract/reads.md, 1.2).
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Hash, Debug)]
pub struct WaitPosition {
    pub place: WaitPlace,
    pub task: u64,
    /// Ordinal in this task's full own-wait order, before filters.
    pub order: u32,
}

impl WaitPosition {
    #[must_use]
    pub const fn of(wait: &Wait, now: Wall, order: u32) -> Self {
        let place = match wait.bound {
            Bound::At { at, then: AtBound::Overdue } if at.as_nanos() <= now.as_nanos() => WaitPlace::Overdue { at },
            Bound::At { at, .. } => WaitPlace::Bounded { at },
            Bound::None(_) => WaitPlace::Unbounded,
        };
        Self { place, task: wait.task, order }
    }
}

/// A bounded window of one project's live waits.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaitPage {
    pub now: Wall,
    pub rows: List<WaitRow>,
    pub after: Option<Cursor>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaitRow {
    pub chip: documents::Chip,
    pub wait: Wait,
    // Kept so the protocol may cut the page at its byte window.
    pub position: WaitPosition,
}

/// An ended index's rows, or no index for these query keys.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "the ended group carries its inline owner cursor, priced in the answer bound"
)]
pub enum EndedGroup {
    Rows { rows: List<documents::TaskLine>, next: Option<Cursor>, cut: bool },
    None,
}
/// Exactly one terminal, held until its preceding decisions are durable.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Answer {
    Timeline(Box<TimelinePage>),
    /// Retained live text's (attempt, revision), absent if no text is retained.
    RunText(Option<(u64, u64)>),
    /// A run's source text with lifecycle and relationship facts.
    RelatedTaskText(Box<Result<super::run_task::TaskRead, tasks::Refusal>>),
    Models(Box<super::model_read::Page>),
    /// A run's bounded page of recalled entries, kept in its call record.
    Recalled {
        entries: Box<[notes::Entry]>,
        more: bool,
    },
    /// One source text chunk.
    TaskText(Box<super::TaskText>),
    Setting(Box<SettingDocument>),
    Revision(Box<RevisionAnswer>),
    Revisions(Box<RevisionsPage>),
    /// A task query's two groups.
    Tasks(Box<TaskPage>),
    Waits(Box<WaitPage>),
    /// A current document.
    Document(Box<Document>),
    /// An ended or decided object, with kept actor and wall time.
    Ended(Box<Ended>),
    /// A bounded list page.
    Page(Box<Page>),
    Processes(Box<ProcessPage>),
    Output(Box<OutputPage>),
    /// No value is available.
    None(Why),
}
/// Facts present only on an application's held read reply. The client still
/// receives `Answer` alone (jig/docs/design/domain/engine/peers.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ApplicationFacts {
    Task(Box<jig_domain_contract::parts::TaskFacts>),
    /// One entry per task in the two answer groups, live before ended.
    Tasks(List<jig_domain_contract::parts::TaskFacts>),
    Project(Box<ProjectFacts>),
    /// A project's current addressed needs in census order, independent of the client page.
    ProjectNeeds(List<NeedFacts>),
    Settings(SettingsWindow),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NeedFacts {
    pub entry: jig_domain_people::Entry,
    /// The task asking this question, only while the ticket is unanswered.
    pub asker: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectFacts {
    pub role: jig_domain_people::Role,
    /// The current roster, without the client document's line cut.
    pub members: List<documents::Member>,
    pub policy: jig_domain_authority::Policy,
    pub templates: Box<[crate::Template]>,
    pub charters: List<CharterFacts>,
    /// Configured models, including withdrawn ones, in index order.
    pub models: List<ModelFacts>,
    pub offer: List<documents::Offered>,
    pub settings: SettingsWindow,
    /// Current revision marks of connector settings scoped to this project.
    pub application_settings: List<(crate::settings::Setting, Option<u32>)>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterFacts {
    pub number: u32,
    pub name: Option<Box<[u8]>>,
    pub workspace: jig_domain_contract::parts::WorkspacePolicy,
    pub agents: bool,
    /// Policy's leading sentence, in the document text bound.
    pub instructions: documents::Text,
    pub model: crate::Model,
    pub alternatives: Box<[crate::Model]>,
    pub rest: bool,
    pub wake: tasks::WakePolicy,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModelFacts {
    /// Zero-based configured index, also the offer's model identity.
    pub index: u8,
    pub model: crate::Model,
    pub shown: Option<Box<[u8]>>,
    /// The current catalogue row is withdrawn.
    pub withdrawn: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SettingsWindow {
    pub newest: u32,
    pub oldest: u32,
}

/// Refusal facts which reveal no invisible object identity.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Why {
    /// Missing, or invisible to the party.
    Unknown,
    /// A construction or load bound prevents admission.
    Busy,
    /// Required retained rows are no longer retained.
    Gone,
    /// The visible turn could not fit the read budget; original payload bytes.
    TooLarge { bytes: u64 },
    /// The first row needs more joins than the whole read bound.
    TooLinked { joins: u32 },
    /// The visible turn frame or page continuation was malformed.
    Malformed,
    /// The read's sign-in is unknown to a ready engine, ended or expired.
    SignedOut,
}
#[must_use]
pub fn record_bytes(value: &Record) -> Option<u64> {
    let carrier = u64::try_from(size_of::<Record>()).ok()?;
    let owned = match value {
        Record::Tasks(value) => tasks::stored_bytes(value)?,
        Record::Core(CoreRecord::Turn(value)) => len_u64(value.transcript.len()),
        Record::Core(CoreRecord::Terminal(value)) => tasks::terminal_bytes(&value.end)?,
        Record::Core(CoreRecord::EscalationDecision(value)) => match &value.decision {
            jig_domain_people::EscalationDecision::Reject { reason } => len_u64(reason.len()),
            jig_domain_people::EscalationDecision::Release | jig_domain_people::EscalationDecision::Pass => 0,
        },
        Record::Core(CoreRecord::ProposalDecision(_)) => 0,
        Record::Notes(notes::Record::Entry(entry)) => len_u64(entry.body.len())
            .checked_add(len_u64(entry.description.len()))?
            .checked_add(List::<u64>::price(entry.references.len())?)?
            .checked_add(match &entry.scope {
                notes::Scope::Party { .. }
                | notes::Scope::Deployment
                | notes::Scope::Project { .. }
                | notes::Scope::Goal { .. } => 0,
                notes::Scope::Resources { pattern, .. } => {
                    let mut total = u64::try_from(size_of_val(pattern)).ok()?;
                    total = total.checked_add(u64::try_from(size_of_val(pattern.segments.as_ref())).ok()?)?;
                    total = total.checked_add(match &pattern.last {
                        notes::Last::Exact(bytes) | notes::Last::Open(bytes) => len_u64(bytes.len()),
                    })?;
                    for segment in &pattern.segments {
                        total = total.checked_add(len_u64(segment.len()))?;
                    }
                    total
                }
            })?,
        Record::Core(
            CoreRecord::Settings(_)
            | CoreRecord::Deployment(_)
            | CoreRecord::RunProof(_)
            | CoreRecord::Part(_)
            | CoreRecord::Call(_)
            | CoreRecord::Projection(_),
        )
        | Record::People(_)
        | Record::Notes(notes::Record::Line(_))
        | Record::Accounts(_) => return None,
    };
    carrier.checked_add(owned)
}
#[must_use]
pub fn row_bytes(row: &Row) -> Option<u64> {
    let mut total = u64::try_from(size_of::<Row>())
        .ok()?
        .checked_add(record_bytes(&row.value)?)?
        .checked_add(match &row.owner {
            Some(owner) => tasks::task_bytes(owner)?,
            None => 0,
        })?
        .checked_add(match &row.summary {
            Some(summary) => tasks::summary_bytes(summary)?,
            None => 0,
        })?
        .checked_add(u64::try_from(size_of_val(row.ancestors.as_ref())).ok()?)?
        .checked_add(match &row.related {
            Some(value) => record_bytes(value)?,
            None => 0,
        })?
        .checked_add(u64::try_from(size_of_val(row.linked.as_ref())).ok()?)?;
    for linked in &row.linked {
        total = total.checked_add(tasks::task_bytes(linked)?)?;
    }
    Some(total)
}
/// One setting's value, or an application setting's state and size (jig/docs/design/client/domain/contract/reads.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SettingDocument {
    pub overlay: Option<Box<crate::settings::Overlay>>,
    pub setting: crate::settings::Setting,
    pub revision: u32,
    pub value: Option<crate::settings::Value>,
    pub application: Option<crate::settings::application::State>,
    pub proposed: Option<crate::settings::application::SizedEdit>,
    pub project: Option<Box<ProjectCharterDocument>>,
}
/// The whole project charter beside the deployment setting (jig/docs/design/domain/engine/project-charters.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectCharterDocument {
    pub name: Box<[u8]>,
    pub revision: u64,
    pub source: Box<[u8]>,
    pub settings: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[crate::CharterPart]>,
}
/// Revision values leave through the protocol's single-value byte admission.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RevisionAnswer {
    Revision { revision: crate::settings::Revision, value_bytes: u64 },
    Forgotten { oldest: u32 },
    Unknown,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RevisionEdit {
    Set,
    Removed,
    Reset,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RevisionItemHead {
    pub setting: crate::settings::Setting,
    pub edit: RevisionEdit,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RevisionRow {
    pub head: crate::settings::Head,
    pub items: List<RevisionItemHead>,
    pub more: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RevisionsPage {
    pub rows: List<RevisionRow>,
    pub next: Option<u32>,
    pub forgotten: bool,
}

/// An exclusive wall-index position in one party's first-page snapshot.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TimelinePosition {
    pub party: u64,
    pub task: u64,
    pub snapshot: u64,
    pub epoch: u64,
    pub at: tasks::Newest,
    pub source: u64,
    pub number: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelinePage {
    pub events: List<tasks::timeline::TimelineEvent>,
    pub next: Option<TimelinePosition>,
}

/// The store supplies the addressed task's project even for an empty cut or an
/// invalid continuation, so completion can apply current visibility first.
#[derive(Hash, Debug)]
pub struct TimelineRows {
    pub task: u64,
    pub project: u32,
    pub page: Result<TimelinePage, Why>,
}
