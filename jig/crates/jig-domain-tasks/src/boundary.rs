//! Root-to-tasks semantic inputs and tasks-to-root persistence/lifecycle outputs
//! (domain/tasks/README.md, sections 2–4 and domain/tasks/lifecycle.md).
//! Inputs have no protocol bytes or connector events. Root authorizes them,
//! owns exact transport replay and commits related rows/effects atomically.
pub use jig_domain_contract::ops::{
    Added, DelegateState, InvalidResult, PersonOffer, PersonStallNotice, PersonWait, Problem, QuestionAnswerer,
    Refusal, Revisions, RunContext, Status,
};
pub use jig_domain_contract::resources::{SavedResource, Writer};

use crate::{Authority, Class, Funder, Numbers, Tries};
use crate::{HoldKind, ResourceKind};
use alloc::boxed::Box;
pub use jig_domain_contract::ops::{
    Active, Bound, Cadence, ChangeTitle, CharterScope, Circle, Closing, Contract, Deadline, End, Ending, Exceeded,
    Executor, FieldRule, Hold, HoldSource, JobSpec, Message, MessageKind, New, NoticeState, Parameter, Party, Passed,
    PersonAddress, Phase, RecurringOverlap, RecurringTemplate, ResultField, ResultFollowups, ResultKind, ResultsWake,
    Spec, Stage, SubscriptionKind, SuspendWhy, Suspended, TaskResult, Verdict, WakePolicy, WakeRule, Was, Word,
};
pub use jig_domain_contract::procedures::{DelegationContext, ProcedureDecision, ProcedureMessage, StepEnd};
pub use jig_domain_contract::resources::{Holding, IdleBound, Name};
pub use jig_domain_contract::topics::{NewsClass, Subscription};
use skein_lib::{List, ReplyTo, Wall};

/// A connector's procedure whose tasks, made with a pending dependency, are active and
/// kept rather than waiting (jig/docs/design/domain/connectors-procedures.md, 1.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct KeptStart {
    pub connector: u16,
    pub code: u32,
}

/// What a connector's procedure reads (jig/docs/design/domain/connectors-procedures.md, 1.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProcedureTakes {
    pub connector: u16,
    pub code: u32,
    pub words: bool,
    pub questions: bool,
}

/// The shared inbox classification (domain/tasks/messages.md, section 1, and domain/tasks/inbox.md, section 1, and domain/tasks/messages.md, section 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MessageFamily {
    Spoken(Spoken),
    Hint(Hint),
    Slot(Slot),
    Separate(Separate),
    Result,
    Virtual,
}

/// Words admitted from a party or a referenced task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spoken {
    Words,
    Question,
    Answer { question: u64 },
}

/// Merged hints, most attached to subscriptions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hint {
    Notice { subscription: u64, target: u64, state: NoticeState },
    Timer { subscription: u64 },
    Cadence,
    News { subscription: u64, class: NewsClass },
}

/// Control messages entering through reserved inbox room (domain/tasks/inbox.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Slot {
    EffectNotMade,
    SettingsDecision,
    ProposalDecision,
    QuestionAnswered,
    QuestionOwed,
    QuestionEnded,
    PersonStalled,
}

/// Messages with separately priced inbox slots (jig/docs/design/domain/tasks/lifecycle-endings.md, 1, and jig/docs/design/domain/tasks/inbox.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Separate {
    Amendment,
    FinishRequested,
    Met,
    NothingAwaited,
}

/// An unanswered question, its first answerer, and its current offer if passed up.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionCredit {
    pub number: u64,
    pub answerer: Party,
    /// The logical addressed party.
    pub asked: Party,
    /// Position of the question activity in the owning task record.
    pub line: u64,
    pub offer: Option<QuestionOffer>,
    /// The addressed task before admission passed the question to its reader.
    pub passed: Option<Passed>,
}

/// The current holder and its new waiting interval. Only a task needs a relay word.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionOffer {
    pub holder: crate::EscalationHolder,
    pub since: Wall,
    pub relay: Option<QuestionRelay>,
    pub holding: Option<crate::HoldingState>,
    pub context: Option<crate::Deferral>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionRelay {
    pub entry: u64,
    pub words: Box<[u8]>,
}

/// A holding's projected, core-numbered delivery (jig/docs/design/domain/tasks/deferrals.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoldingEntryKind {
    Reminder,
    Met,
    Offer,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldingEntry {
    pub holding: HoldingRef,
    pub kind: HoldingEntryKind,
}

/// The holding for which the entry is numbered.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HoldingRef {
    Decision { decision: crate::DecisionRef },
    Question { question: u64 },
    Connector { connector: u16, subject: Box<[u8]>, generation: u64 },
    Message { message: u64 },
}

/// Work kept for a connector beside the holder's inbox.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ConnectorHolding {
    pub connector: u16,
    pub subject: Box<[u8]>,
    pub generation: u64,
    pub started: Wall,
    pub line: Box<[u8]>,
    pub wakes: bool,
    pub entry: Option<u64>,
    pub state: crate::HoldingState,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NumberedEntry {
    pub entry: HoldingEntry,
    pub number: u64,
}

/// Root-numbered notices for one asker's retired questions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct QuestionNotice {
    pub question: u64,
    pub message: u64,
}

/// The template and period cursor retained with one live recurring task.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecurringState {
    pub template: RecurringTemplate,
    /// Exact IDs of the last accepted template batch, retained after its members end.
    pub last_batch: Box<[u64]>,
    pub last_period: u64,
    pub pending_period: Option<u64>,
}

/// Bounded working-set pointer to an ended result still named by live work.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Stub {
    pub task: u64,
    pub phase: Status,
    /// `Key::Ended(result.raw())` is the retained result row.
    pub result: skein_lib::Token,
}

/// The task's open suspension on the engine's wall clock (domain/engine/executors.md, 6.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Suspension {
    pub worker: u32,
    pub since: Wall,
    pub until: Wall,
}

/// The most bytes a wait source can carry.
pub const WAIT_WORDS: u32 = 512;

/// Durable writer slot. A lost run retains the slot until its connector reads afresh.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WriterSlot {
    pub number: u64,
    pub resource: Name,
    pub writer: Writer,
    pub lost: bool,
}

/// Last durable connector report of one pool's current admission capacity.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PoolSlots {
    pub number: u64,
    pub pool: Name,
    pub slots: u32,
}

/// The first accepted person answer, independent of the temporary role claim.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PersonAnswer {
    pub by: u64,
    pub at: Wall,
}

/// One committed turn's reply reference (domain/people/README.md, section 5).
/// Retained hints form the newest (wall time, reply ordinal) prefix, independently of `last_reply`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ReplyHint {
    pub number: u64,
    pub activity: u64,
    pub attempt: u64,
    pub turn: u32,
    pub at: Wall,
}

/// Settings revisions retained live and ended (domain/engine/settings.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SettingsRevision {
    /// The newest revision when the task was made, whatever its parent's.
    pub task: u32,
    /// The revision its agent run was prepared under; none between attempts.
    pub run: Option<u32>,
}

/// A parked `news` interval (domain/engine/waits.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NewsWait {
    pub since: Wall,
    pub quiet_wakes: u32,
}

/// A task's executor and the state only that executor can hold (jig/docs/design/domain/tasks/record.md, 1–2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "inline parts shrink the record without a separate allocation")]
pub enum ExecutorPart {
    Agent(AgentPart),
    Procedure(ProcedurePart),
    Person(PersonPart),
    Job(JobPart),
}

/// A standing task’s schedule and durable turn cursor (domain/tasks/cadence.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CadenceState {
    pub cadence: Cadence,
    pub last_turn: Wall,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AgentPart {
    pub charter: u32,
    /// The name of the charter in that set, if this task was bound.
    pub scope: Option<crate::CharterRef>,
    /// Agent instruction replacement; absent uses the configured charter default.
    pub instructions: Option<Box<[u8]>>,
    /// An agent task's LLM choice, kept as given and changed only by an amendment
    /// (domain/tasks/README.md, section 3 and domain/tasks/changes.md).
    pub llm: Option<crate::LlmChoice>,
    /// The choice's own effort names; absent for an unbound positional choice or no choice.
    pub effort_names: Option<Box<[crate::SavedEffort]>>,
    /// Main account from the last successful checked claim, independent of its preference.
    pub kept_account: Option<u32>,
    /// The task's LLM choice changed while this Open run was live: the next message for it
    /// stops the run rather than reach it (domain/tasks/changes.md).
    pub llm_changed: bool,
    /// Committed cumulative expense of the current attempt; a `new` `Claim` resets only this
    /// attempt baseline, not total direct spend.
    pub run_spent: u64,
    /// Unspent part of this attempt's reserved run allowance, included in `numbers.reserved`.
    pub run_reserved: u64,
    pub run: HostedRun,
    pub talk: Option<crate::Talk>,
    /// The standing task's current session (jig/docs/design/domain/tasks/standing.md, 7).
    pub session: Option<crate::Session>,
    pub cadence: Option<CadenceState>,
    /// The live closer-ended task’s most recent judged finish.
    pub parked_result: Option<TaskResult>,
    /// Messages the current attempt's run refused; untaken by later fences of that attempt.
    pub refused: Box<[u64]>,
    pub news_wait: Option<NewsWait>,
    /// Consecutive committed reply ordinal across attempts.
    pub last_reply: u64,
    /// Newest opaque reply hints, bounded by `inbox_messages`; older lines are store-loaded.
    pub replies: Box<[ReplyHint]>,
    /// A result-created proposal keeps closing at its delegate gate until decided.
    pub result_proposal: bool,
    /// Exact result-created task identities, retained after delegates end or are taken.
    /// A result admits one batch, directly or through its accepted proposal.
    pub result_followups: Box<[u64]>,
    /// The connector's live assignments, oldest generation first by arrival.
    pub connector_holdings: Box<[ConnectorHolding]>,
    /// Latest newly admitted contiguous turn in the current attempt; `new` `Claim` starts at zero.
    pub turn: u32,
    /// Directing words and answers taken by a run but not recorded, in increasing message order
    /// (jig/docs/design/domain/tasks/inbox.md, 1).
    pub unrecorded: Box<[crate::KeptMessage]>,
    /// Some attempt of this task committed a turn, so its next preparation must read its transcript.
    pub ever_turned: bool,
    /// Stored idle-wake watermark; it wakes nothing.
    /// (jig/docs/design/domain/tasks/lifecycle.md, 2).
    pub words_woken: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcedurePart {
    pub connector: u16,
    pub code: u32,
    /// The first concluding party and decision (domain/tasks/gatherings.md, 3).
    pub concluded: Option<crate::Concluded>,
    /// Durable core recurring template and last considered period.
    pub recurring: Option<Box<RecurringState>>,
    /// Dependencies started from, in first-marked order, each once (domain/connectors-procedures.md, 1.1).
    pub started_from: Box<[u64]>,
    /// A procedure batch refused for live task room (domain/connectors-procedures.md, 1.2).
    pub room_wait: Option<crate::RoomWait>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PersonPart {
    pub address: PersonAddress,
    /// Current role-task holder; direct-person tasks never need a claim.
    pub taken_by: Option<u64>,
    /// The first accepted answer, retained after the role claim is cleared.
    pub person_answer: Option<PersonAnswer>,
    /// The interval starts when dependency and resource waits clear.
    pub person_wait: Option<PersonWait>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct JobPart {
    pub kind: u32,
    pub run: HostedRun,
}

/// State retained across a hosted task's attempts (jig/docs/design/domain/tasks/record.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HostedRun {
    /// Whether this activation continues across retries and kept parks (standing.md, 5.1).
    pub activation_open: bool,
    /// Why this activation runs (jig/docs/design/domain/tasks/messages.md, 6).
    pub reasons: crate::Reasons,
    /// The kinds the claimed attempt is offered (jig/docs/design/domain/tasks/messages.md, 6).
    pub offered: crate::Reasons,
    /// First matching task start report: root reports placement or adoption, not agent or tool start.
    /// Retained through holds and the terminal; a new claim clears it.
    pub run_since: Option<Wall>,
    /// The classified failure or pre-execution refusal that last paused this activation.
    pub retry_notice: Option<crate::RetryNotice>,
    /// A narrowing or next-turn message stopped the current run; its terminal starts the task anew.
    pub narrowing: bool,
    /// Resource names with saved state, ordered and unique.
    pub saved: Box<[SavedResource]>,
    /// Most recently accepted activation-terminal attempt while the task remains live; not an exact
    /// transport replay receipt.
    pub last_answer: Option<u64>,
    /// Per-class failure history used with the configured retry policy.
    pub tries: Tries,
    /// Last invalid result's contract reason, kept through the next preparation.
    pub invalid_result: Option<InvalidResult>,
    /// Saturating pre-execution refusal counter used for pauses rather than failure tries.
    pub refusals: u32,
    /// Current attempt (domain/tasks/lifecycle.md, 12.1).
    pub open_attempt: Option<crate::OpenAttempt>,
    /// Worker and window kept until leaving due and preparing (domain/engine/executors.md, 6.2).
    pub suspension: Option<Suspension>,
    /// Nanoseconds spent in closed suspensions.
    pub suspended: u64,
    /// The latest attempt ended suspended because its worker restarted.
    pub restarted: bool,
}

impl HostedRun {
    #[must_use]
    pub fn initial() -> Self {
        Self {
            activation_open: false,
            reasons: crate::Reasons::FIRST,
            offered: crate::Reasons::ALL,
            run_since: None,
            retry_notice: None,
            narrowing: false,
            last_answer: None,
            tries: Tries::NONE,
            invalid_result: None,
            refusals: 0,
            saved: Box::new([]),
            open_attempt: None,
            suspension: None,
            suspended: 0,
            restarted: false,
        }
    }
}

impl ExecutorPart {
    #[must_use]
    pub fn new(executor: Executor) -> Self {
        match executor {
            Executor::Agent { charter } => Self::Agent(AgentPart {
                charter,
                scope: None,
                instructions: None,
                llm: None,
                effort_names: None,
                kept_account: None,
                llm_changed: false,
                run_spent: 0,
                run_reserved: 0,
                run: HostedRun::initial(),
                session: None,
                cadence: None,
                talk: None,
                parked_result: None,
                words_woken: 0,
                unrecorded: Box::new([]),
                news_wait: None,
                refused: Box::new([]),
                last_reply: 0,
                replies: Box::new([]),
                result_proposal: false,
                result_followups: Box::new([]),
                connector_holdings: Box::new([]),
                turn: 0,
                ever_turned: false,
            }),
            Executor::Procedure { connector, code } => Self::Procedure(ProcedurePart {
                connector,
                code,
                concluded: None,
                recurring: None,
                started_from: Box::new([]),
                room_wait: None,
            }),
            Executor::Person(address) => {
                Self::Person(PersonPart { address, taken_by: None, person_answer: None, person_wait: None })
            }
            Executor::Job { kind } => Self::Job(JobPart { kind, run: HostedRun::initial() }),
        }
    }
}

/// How a task was made, independent of how it ends.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskPurpose {
    Ordinary,
    Closer,
}

impl TaskPurpose {
    #[must_use]
    pub const fn from_closer_marker(closer: bool) -> Self {
        if closer { Self::Closer } else { Self::Ordinary }
    }

    #[must_use]
    pub const fn is_closer(self) -> bool {
        match self {
            Self::Ordinary => false,
            Self::Closer => true,
        }
    }
}

/// Owned durable task state emitted to root storage; root uses `RunContext` for preparation and
/// does not maintain a mutable copy of this ledger. (domain/tasks/README.md, section 3 and domain/tasks/lifecycle.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the stored task facts change independently")]
pub struct TaskRecord {
    /// Work root number, unchanged by a move of the task or an ancestor.
    pub work: u64,
    pub recipe: Option<crate::RecipeName>,
    /// The work root's recipe names at the decision that ended it.
    pub kept_recipes: Option<Box<crate::WorkRecipes>>,
    /// Lifetime creations by recipe, keyed by name so a move cannot reset a count.
    pub recipe_counts: Box<[crate::RecipeCount]>,
    /// The application's own delegate (including machinery beneath a gathering, not a party's join).
    pub application_delegate: bool,
    pub wake_mark: bool,
    /// The question this application-made person task serves, if it is a card.
    pub card: Option<crate::CardLink>,
    /// The live closer's task number (jig/docs/design/domain/tasks/README.md, 3, and jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
    pub closer: Option<u64>,
    /// Whether Jig generated this task as a closer, independent of the requester's live link.
    pub purpose: TaskPurpose,
    /// The placed hold holding this task, whatever its phase says (domain/tasks/lifecycle-holds.md, 2).
    pub placed: Option<u64>,
    /// Settings read by this task and its run (domain/engine/settings.md, 3).
    pub settings: SettingsRevision,
    pub charters: u64,
    /// Opaque application label, immutable after creation.
    pub label: u32,
    /// Immutable engine flags.
    pub flags: crate::Flags,
    /// Last words heard, turn committed or delegate ended; creation until then.
    pub last_activity: Wall,
    /// Lifetime ended descendants, summed as each delegate ends; counts saturate.
    pub ended_below: crate::Endings,
    pub ended_delegates: crate::Endings,
    /// Direct ordinary done and failed delegates; when absent, use `ended_delegates`.
    pub ordinary_endings: Option<crate::SummaryEndings>,
    pub timeline: Option<crate::timeline::TimelineProgress>,
    /// Newest question and answer activity positions, at most `inbox_messages`.
    pub question_lines: Box<[crate::QuestionLine]>,
    /// Latest hold milestone; zero before the first hold.
    pub hold: u64,
    /// Newest decided proposal history positions, at most `inbox_messages`.
    pub proposal_rows: Box<[crate::ProposalRow]>,
    /// A cancel asked this task to finish by a durable deadline.
    pub grace: Option<crate::grace::Grace>,
    /// Independent revisions retained in live and ended records.
    pub revisions: Revisions,
    /// Injected creation time used to order active person tasks in derived inboxes.
    pub created_at: Wall,
    /// Wall time of the last decision that changed this retained row.
    pub changed: Wall,
    /// Injected wall time at which the current lifecycle phase began.
    pub phase_since: Wall,
    /// When the present hold first wrote its line; older rows fall back to `phase_since`.
    pub held_since: Option<Wall>,
    /// Injected time of the durable ending, used for newest-first result pages.
    pub ended_at: Option<Wall>,
    /// Last committed semantic change to this task; history rows are keyed by this sequence.
    pub revision: u64,
    /// Last lifecycle milestone, independent of semantic amendments and proposals.
    pub milestone: u64,
    /// Last immutable activity position; restored with live state, never reused.
    pub activity: u64,
    /// Actual activation cause, retained through preparation and restart.
    pub due_reason: crate::Why,
    /// Root-issued commit order for an ended result; zero while live and until the root saves an ending.
    pub result_position: u64,
    /// One bounded semantic held-chat decision and checked revision. Root owns
    /// authentication, routing and retained receipts.
    pub escalation: crate::Escalation,
    /// At most one pending action awaiting a holder; its terminal leaves live memory as history.
    pub proposal: Option<Box<crate::Proposal>>,
    /// Stable never-reused deployment task identity.
    pub number: u64,
    pub project: u32,
    /// Original current requester topology, distinct from the financial funder.
    pub requester: Party,
    /// Requester-tree root identity, equal to number for a top-level task.
    pub root: u64,
    /// Structural depth below that root, bounded by `Limits::depth`.
    pub depth: u32,
    pub part: ExecutorPart,
    /// Goal priority retained with the task for project ordering.
    pub tracked: Option<u32>,
    /// The requester-given name, distinct from the spec title.
    pub name: Option<Box<[u8]>>,
    /// Owned bounded specification; live state has empty retained inputs.
    pub spec: Spec,
    pub contract: Contract,
    /// Owned bounded permission carrier checked by root policy, not by tasks.
    pub authority: Authority,
    /// Authentic current-allotment accounting, updated atomically with lifecycle admission.
    pub numbers: Numbers,
    /// Source of the current allotment, kept separate from requester ancestry.
    pub funder: Funder,
    /// Admitted dependency identities, bounded by `Limits::dependencies`: those named at creation,
    /// then those amendments added, the oldest first (domain/tasks/changes.md).
    pub dependencies: Box<[u64]>,
    /// The dependencies an amendment added, each with when and by whom, in their order among
    /// `dependencies`.
    pub added: Box<[Added]>,
    /// `Exact` still-live subset of dependencies, bounded by `Limits::dependencies`; removed once
    /// per dependency end in the same decision. A waiting task waits for them; an active one is
    /// kept by them (domain/tasks/lifecycle-endings.md, 1). Restoration checks fit and required links.
    pub waiting_on: Box<[u64]>,
    /// Resources currently held or awaited; a connector may pass a failed delegate's hold to its tree root during release.
    pub holdings: Box<[Holding]>,
    /// True only after the whole requested set has been taken.
    pub holds_taken: bool,
    /// First wall time at which dependencies cleared but a hold was unavailable: the task's
    /// place in its queues.
    pub hold_wait_since: Option<Wall>,
    /// When the wait bound counts from, if not from `hold_wait_since`: a task that left its
    /// queues for a dependency added or a circle comes back at its place, its bound counted
    /// afresh (domain/tasks/holds.md, 2 and 7).
    pub hold_bound_since: Option<Wall>,
    /// Current live direct delegates, bounded by `Limits::delegates`; requester ending waits until
    /// they are gone.
    pub delegates: Box<[u64]>,
    /// Introduced peer tasks this task may message or name as a live dependency.
    pub references: Box<[u64]>,
    /// Open questions with one reserved answer slot apiece.
    pub questions: Box<[QuestionCredit]>,
    /// Incoming procedure questions that still keep space for a notice.
    pub notice_credits: Box<[crate::NoticeCredit]>,
    /// Standing interests that end with the task.
    pub subscriptions: Box<[Subscription]>,
    /// Current wake and batching policy.
    pub wake: WakePolicy,
    /// Newest message ever admitted, including those taken by committed turns.
    pub last_message: u64,
    /// Whole unread words in increasing root message order.
    pub inbox: Box<[Word]>,
    /// Lifetime tasks made in this subtree, including itself, bounded by `Limits::tree_tasks`;
    /// ending delegates does not return capacity.
    pub made: u32,
    /// Latest root-issued attempt identity; `new` claims must strictly increase it.
    pub attempt: u64,
    /// Current lifecycle or the retained final outcome.
    pub phase: Phase,
    /// A question-form message to its requester has been admitted; never cleared.
    pub asked_requester: bool,
}

/// The specification's first line, without its line feed.
pub(crate) fn first_line(words: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(words, b"\n").unwrap_or(words.len());
    words.get(..end).expect("first line inside words")
}

impl TaskRecord {
    /// The requester's name for the task, or its whole first specification line.
    #[must_use]
    pub fn title(&self) -> &[u8] {
        match &self.name {
            Some(name) => name,
            None => first_line(&self.spec.words),
        }
    }

    /// Was this task generated by Jig to close its requester?
    #[must_use]
    pub const fn is_closer(&self) -> bool {
        self.purpose.is_closer()
    }

    /// Ordinary direct delegates that ended done or failed.
    #[must_use]
    pub fn ordinary_ended_delegates(&self) -> crate::SummaryEndings {
        self.ordinary_endings
            .unwrap_or(crate::SummaryEndings { done: self.ended_delegates.done, failed: self.ended_delegates.failed })
    }

    /// Project the cold part of a live record, ready for the store.
    #[must_use]
    pub fn live_cold(&self) -> Stored {
        Stored::LiveCold {
            number: self.number,
            spec: Box::new(self.spec.clone()),
            contract: self.contract.clone(),
            authority: self.authority.clone(),
            instructions: match self.instructions() {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
        }
    }

    #[must_use]
    pub fn executor(&self) -> Executor {
        match &self.part {
            ExecutorPart::Agent(agent) => Executor::Agent { charter: agent.charter },
            ExecutorPart::Procedure(procedure) => {
                Executor::Procedure { connector: procedure.connector, code: procedure.code }
            }
            ExecutorPart::Person(person) => Executor::Person(person.address),
            ExecutorPart::Job(job) => Executor::Job { kind: job.kind },
        }
    }

    #[must_use]
    pub const fn agent(&self) -> Option<&AgentPart> {
        match &self.part {
            ExecutorPart::Agent(part) => Some(part),
            ExecutorPart::Procedure(_) | ExecutorPart::Person(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn agent_mut(&mut self) -> Option<&mut AgentPart> {
        match &mut self.part {
            ExecutorPart::Agent(part) => Some(part),
            ExecutorPart::Procedure(_) | ExecutorPart::Person(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn procedure(&self) -> Option<&ProcedurePart> {
        match &self.part {
            ExecutorPart::Procedure(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Person(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn procedure_mut(&mut self) -> Option<&mut ProcedurePart> {
        match &mut self.part {
            ExecutorPart::Procedure(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Person(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn person(&self) -> Option<&PersonPart> {
        match &self.part {
            ExecutorPart::Person(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Procedure(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn person_mut(&mut self) -> Option<&mut PersonPart> {
        match &mut self.part {
            ExecutorPart::Person(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Procedure(_) | ExecutorPart::Job(_) => None,
        }
    }

    #[must_use]
    pub fn job(&self) -> Option<&JobPart> {
        match &self.part {
            ExecutorPart::Job(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Procedure(_) | ExecutorPart::Person(_) => None,
        }
    }

    #[must_use]
    pub fn job_mut(&mut self) -> Option<&mut JobPart> {
        match &mut self.part {
            ExecutorPart::Job(part) => Some(part),
            ExecutorPart::Agent(_) | ExecutorPart::Procedure(_) | ExecutorPart::Person(_) => None,
        }
    }

    #[must_use]
    pub fn run(&self) -> Option<&HostedRun> {
        match &self.part {
            ExecutorPart::Agent(part) => Some(&part.run),
            ExecutorPart::Job(part) => Some(&part.run),
            ExecutorPart::Procedure(_) | ExecutorPart::Person(_) => None,
        }
    }

    #[must_use]
    pub fn run_mut(&mut self) -> Option<&mut HostedRun> {
        match &mut self.part {
            ExecutorPart::Agent(part) => Some(&mut part.run),
            ExecutorPart::Job(part) => Some(&mut part.run),
            ExecutorPart::Procedure(_) | ExecutorPart::Person(_) => None,
        }
    }

    // Projections for callers that read every executor, with the absent part at its creation value.
    #[must_use]
    pub fn scope(&self) -> Option<&crate::CharterRef> {
        self.agent()?.scope.as_ref()
    }

    #[must_use]
    pub fn instructions(&self) -> Option<&[u8]> {
        self.agent()?.instructions.as_deref()
    }

    #[must_use]
    pub fn llm(&self) -> Option<&crate::LlmChoice> {
        self.agent()?.llm.as_ref()
    }

    #[must_use]
    pub fn effort_names(&self) -> Option<&[crate::SavedEffort]> {
        self.agent()?.effort_names.as_deref()
    }

    #[must_use]
    pub fn kept_account(&self) -> Option<u32> {
        self.agent()?.kept_account
    }

    #[must_use]
    pub fn llm_changed(&self) -> bool {
        match self.agent() {
            Some(agent) => agent.llm_changed,
            None => false,
        }
    }

    #[must_use]
    pub fn run_spent(&self) -> u64 {
        match self.agent() {
            Some(agent) => agent.run_spent,
            None => 0,
        }
    }

    #[must_use]
    pub fn run_reserved(&self) -> u64 {
        match self.agent() {
            Some(agent) => agent.run_reserved,
            None => 0,
        }
    }

    #[must_use]
    pub fn talk(&self) -> Option<crate::Talk> {
        match self.agent() {
            Some(part) => part.talk,
            None => None,
        }
    }

    #[must_use]
    pub fn cadence(&self) -> Option<CadenceState> {
        self.agent()?.cadence
    }

    #[must_use]
    pub fn session(&self) -> Option<crate::Session> {
        match self.agent() {
            Some(part) => part.session,
            None => None,
        }
    }

    #[must_use]
    pub fn parked_result(&self) -> Option<&TaskResult> {
        self.agent()?.parked_result.as_ref()
    }

    #[must_use]
    pub fn refused(&self) -> &[u64] {
        match self.agent() {
            Some(part) => &part.refused,
            None => &[],
        }
    }

    #[must_use]
    pub fn news_wait(&self) -> Option<NewsWait> {
        match self.agent() {
            Some(part) => part.news_wait,
            None => None,
        }
    }

    #[must_use]
    pub fn last_reply(&self) -> u64 {
        match self.agent() {
            Some(part) => part.last_reply,
            None => 0,
        }
    }

    #[must_use]
    pub fn replies(&self) -> &[ReplyHint] {
        match self.agent() {
            Some(part) => &part.replies,
            None => &[],
        }
    }

    #[must_use]
    pub fn result_proposal(&self) -> bool {
        match self.agent() {
            Some(part) => part.result_proposal,
            None => false,
        }
    }

    #[must_use]
    pub fn result_followups(&self) -> &[u64] {
        match self.agent() {
            Some(part) => &part.result_followups,
            None => &[],
        }
    }

    #[must_use]
    pub fn connector_holdings(&self) -> &[ConnectorHolding] {
        match self.agent() {
            Some(part) => &part.connector_holdings,
            None => &[],
        }
    }

    #[must_use]
    pub fn turn(&self) -> u32 {
        match self.agent() {
            Some(part) => part.turn,
            None => 0,
        }
    }

    #[must_use]
    pub fn unrecorded(&self) -> &[crate::KeptMessage] {
        match self.agent() {
            Some(part) => &part.unrecorded,
            None => &[],
        }
    }

    #[must_use]
    pub const fn ever_turned(&self) -> bool {
        match self.agent() {
            Some(part) => part.ever_turned,
            None => false,
        }
    }

    #[must_use]
    pub fn words_woken(&self) -> u64 {
        match self.agent() {
            Some(part) => part.words_woken,
            None => 0,
        }
    }

    #[must_use]
    pub fn offered(&self) -> crate::Reasons {
        match self.run() {
            Some(run) => run.offered,
            None => crate::Reasons::ALL,
        }
    }

    #[must_use]
    pub fn run_since(&self) -> Option<Wall> {
        match self.run() {
            Some(run) => run.run_since,
            None => None,
        }
    }

    #[must_use]
    pub fn retry_notice(&self) -> Option<&crate::RetryNotice> {
        match self.run() {
            Some(run) => run.retry_notice.as_ref(),
            None => None,
        }
    }

    #[must_use]
    pub fn saved(&self) -> &[SavedResource] {
        match self.run() {
            Some(run) => &run.saved,
            None => &[],
        }
    }

    #[must_use]
    pub fn suspension(&self) -> Option<Suspension> {
        match self.run() {
            Some(run) => run.suspension,
            None => None,
        }
    }

    #[must_use]
    pub fn tries(&self) -> Tries {
        match self.run() {
            Some(run) => run.tries,
            None => Tries::NONE,
        }
    }

    #[must_use]
    pub fn last_answer(&self) -> Option<u64> {
        match self.run() {
            Some(run) => run.last_answer,
            None => None,
        }
    }

    #[must_use]
    pub fn open_attempt(&self) -> Option<&crate::OpenAttempt> {
        self.run()?.open_attempt.as_ref()
    }

    #[must_use]
    pub fn taken_by(&self) -> Option<u64> {
        match self.person() {
            Some(part) => part.taken_by,
            None => None,
        }
    }

    #[must_use]
    pub fn person_answer(&self) -> Option<PersonAnswer> {
        match self.person() {
            Some(part) => part.person_answer,
            None => None,
        }
    }

    #[must_use]
    pub fn person_wait(&self) -> Option<PersonWait> {
        match self.person() {
            Some(part) => part.person_wait,
            None => None,
        }
    }

    #[must_use]
    pub fn concluded(&self) -> Option<crate::Concluded> {
        match self.procedure() {
            Some(part) => part.concluded,
            None => None,
        }
    }

    #[must_use]
    pub fn recurring(&self) -> Option<&RecurringState> {
        match self.procedure() {
            Some(part) => part.recurring.as_deref(),
            None => None,
        }
    }

    #[must_use]
    pub fn started_from(&self) -> &[u64] {
        match self.procedure() {
            Some(part) => &part.started_from,
            None => &[],
        }
    }

    #[must_use]
    pub fn room_wait(&self) -> Option<crate::RoomWait> {
        match self.procedure() {
            Some(part) => part.room_wait,
            None => None,
        }
    }
}

pub use crate::index::Key;

/// Tasks-to-root persistence row or root-to-tasks startup restore input; live tasks,
/// funding, writer slots and pool counts are restored before admission.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stored {
    Timeline(Box<crate::timeline::TimelineRow>),
    Summary(Box<crate::TaskSummary>),
    Retention(crate::RetentionRow),
    /// A standing hold, or a lifted hold still named by live tasks.
    PlacedHold(Box<crate::PlacedHold>),
    /// One party's durable update index.
    Update(crate::Update),
    Result(crate::ResultRow),
    EndedByParty(crate::EndedByParty),
    EndedByProject(crate::EndedByProject),
    EndedDelegate(crate::Edge),
    Delegate(crate::Edge),
    /// Earlier activity loaded on demand, never restored as live state.
    Activity(crate::ActivityLine),
    Attempt(crate::AttemptRow),
    Hold(crate::HoldRow),
    /// Pending person-origin goal proposal.
    PersonProposal(Box<crate::PersonProposal>),
    /// A decided person-origin goal proposal, loaded on demand.
    DecidedProposal(Box<crate::PersonProposal>),
    /// A closed funding source, loaded on demand.
    ClosedLedger(crate::FundingRecord),
    /// Committed change read on demand, never restored as live state.
    History(crate::History),
    /// Current bounded live task state, emitted on mutation and admitted once at startup.
    Live(/** Owned boxed live task row; fit and link checks precede activation. */ Box<TaskRecord>),
    Work(Box<crate::WorkRecord>),
    /// The live task's cold part, put only when its fields change (protocol/store/parts.md, 2).
    LiveCold {
        number: u64,
        spec: Box<Spec>,
        contract: Contract,
        authority: Authority,
        instructions: Option<Box<[u8]>>,
    },
    /// Ended task state; root loads it for authenticated result reads, never as
    /// live startup state.
    Ended(
        /** Owned boxed ending retained in root storage; never a live restore input or a replayed result delivery. */
        Box<TaskRecord>,
    ),
    /// Compact durable pointer to a retained result named by live work.
    Stub(Stub),
    /// Finite external source accounting; default startup checks its reservations.
    Ledger(
        /** Finite period/pool accounting owned by tasks and admitted at startup under `Limits::funders`. */
        crate::FundingRecord,
    ),
    /// Occupied writer slot, restored before claims are adopted.
    Writer(WriterSlot),
    /// Last reported pool capacity, restored before hold readiness runs.
    Pool(PoolSlots),
    EndedWorkByProject(crate::EndedWorkByProject),
    EndedTrackedByProject(crate::EndedTrackedByProject),
}

impl Stored {
    /// Pure fixed-size projection of this row's logical `key`; no allocation, mutation, persistence
    /// or lifecycle output.
    #[must_use]
    pub const fn key(&self) -> Key {
        match self {
            Stored::Summary(row) => Key::Summary(row.number),
            Stored::Retention(row) => row.key(),
            Stored::PlacedHold(row) => Key::PlacedHold(row.number),
            Stored::Update(row) => row.key(),
            Stored::EndedByParty(row) => row.key(),
            Stored::EndedByProject(row) => row.key(),
            Stored::EndedWorkByProject(row) => row.key(),
            Stored::EndedTrackedByProject(row) => row.key(),
            Stored::EndedDelegate(row) => Key::EndedDelegate { requester: row.requester, task: row.task },
            Stored::Delegate(row) => Key::Delegate { requester: row.requester, task: row.task },
            Stored::Result(row) => Key::Result { party: row.party, position: row.position },
            Stored::PersonProposal(row) => Key::PersonProposal(row.number),
            Stored::DecidedProposal(row) => Key::DecidedProposal(row.number),
            Stored::ClosedLedger(row) => Key::ClosedLedger(row.funder),
            Stored::History(row) => Key::History { task: row.task, revision: row.revision },
            Stored::Activity(row) => Key::Activity { task: row.task, position: row.position },
            Stored::Attempt(row) => Key::Attempt { task: row.task, attempt: row.attempt },
            Stored::Hold(row) => Key::Hold { task: row.task, position: row.position },
            Stored::Timeline(row) => Key::Timeline {
                task: row.address,
                at: crate::Newest::of(row.event.at.as_nanos()),
                source: row.event.task.task,
                number: row.event.number,
            },
            Stored::Live(record) => Key::Live(record.number),
            Stored::LiveCold { number, .. } => Key::LiveCold(*number),
            Stored::Work(row) => Key::Work(row.root),
            Stored::Ended(record) => Key::Ended(record.number),
            Stored::Stub(stub) => Key::Stub(stub.task),
            Stored::Ledger(record) => Key::Ledger(record.funder),
            Stored::Writer(slot) => Key::Writer(slot.number),
            Stored::Pool(row) => Key::Pool(row.number),
        }
    }
}

/// Lifecycle acknowledgement classification, not an exact payload replay proof; exact transport
/// replay is the root's responsibility. (domain/tasks/lifecycle.md, section 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Accepted {
    /// This event newly admitted the task transition or turn.
    New,
    /// `Unpriced` terminal attempt equals the live task's recorded `last_answer`; root remains
    /// responsible for exact payload proof.
    Already,
}

/// Root-issued semantic task/finance inputs after authorization and transport fencing;
/// notifications have no reply destination and may be ignored if stale. (domain/tasks/README.md, section 4 and domain/tasks/lifecycle.md).
#[derive(PartialEq, Eq, Hash, Debug)]
#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::large_enum_variant, reason = "proposed operations stay inline and are priced by size_of")
)]
pub enum Event {
    /// Release tasks held for budget when the deployment stops enforcing spend.
    ReleaseBudgetHolds,
    /// Record a live task's kept words. Root checks that the caller is its run
    /// (jig/docs/design/domain/tasks/inbox.md, 1).
    RecordWords {
        reply_to: ReplyTo,
        task: u64,
        messages: Box<[u64]>,
    },
    /// Root-authorized concluding word (domain/tasks/gatherings.md, 3).
    Conclude {
        reply_to: ReplyTo,
        by: u64,
        task: u64,
    },
    /// Close project rows (jig/docs/design/domain/tasks/changes.md).
    CloseProject {
        project: u32,
    },
    /// Root-checked placement; the root numbers it and judges standing, the child judges room.
    Place {
        reply_to: ReplyTo,
        hold: crate::PlacedHold,
    },
    /// Root-checked lift naming the placed hold revision (domain/tasks/lifecycle-holds.md, 2).
    Lift {
        reply_to: ReplyTo,
        by: Party,
        hold: u64,
        revision: u64,
        with_tasks: bool,
    },
    /// Move eligible live agent tasks on `from`, or every older revision, to the newest (domain/engine/settings.md, 4).
    MoveToNewest {
        from: Option<u32>,
    },
    /// Remap live rows after a stock return and, if `moving`, advance compatible tasks
    /// in the same step (domain/engine/settings-catalogue.md, 1).
    ModelsMoved {
        moves: Box<jig_domain_contract::ModelMoves>,
        moving: bool,
    },
    /// Replace held charter versions and name the newest settings after a commit or start
    /// (domain/engine/settings.md, 2 and 3).
    Charters {
        newest: u32,
        charters: Box<[crate::CharterModels]>,
        catalogue: Box<[crate::CatalogueModel]>,
    },
    /// One project's party operations, admitted in order and made whole.
    Compound {
        reply_to: ReplyTo,
        by: Party,
        project: u32,
        operations: List<crate::Operation>,
        period: u64,
        pool_budget: u64,
        period_budget: u64,
    },
    /// The deployment closes one person's conversation. Candidate moves that cannot be made become cancellations.
    CloseForPerson {
        reply_to: ReplyTo,
        task: u64,
        operations: List<crate::Operation>,
        context: crate::CompoundContext,
    },
    /// Latest connector admission rule for this individual resource.
    Resource {
        name: Name,
        hold: HoldKind,
    },
    /// Current adoption access for a named resource in one project.
    ResourceAccess {
        project: u32,
        name: Name,
        access: ResourceAccess,
    },
    /// Install one connector's bounded resource-kind configuration.
    Kinds {
        connector: u16,
        kinds: Box<[ResourceKind]>,
    },
    /// Connector reports its current slot count for one opaque pool.
    Slots {
        pool: Name,
        slots: u32,
    },
    /// Connector reports that a holder's allocation in this pool vanished.
    AllocationGone {
        pool: Name,
        task: u64,
    },
    /// Connector facts changed for one idle procedure; a due step is offered once.
    WakeProcedure {
        task: u64,
    },
    /// Root admits a person's goal proposal after validating policy and shape.
    ProposePerson {
        reply_to: ReplyTo,
        proposal: crate::PersonProposal,
    },
    /// Withdraw the proposing party's pending proposal.
    WithdrawPersonProposal {
        reply_to: Option<ReplyTo>,
        proposer: u64,
        proposal: u64,
    },
    /// Root commits a policy holder's decision on a person-origin goal proposal.
    DecidePersonProposal {
        reply_to: ReplyTo,
        proposer: u64,
        proposal: u64,
        by: Party,
        message: Option<u64>,
        decision: crate::ProposalDecision,
        revision: Option<u32>,
    },
    /// A newly opened project period makes the core recurring procedure due.
    TickRecurring {
        task: u64,
        period: u64,
    },
    /// A subscribed top-level procedure receives its next period's task and spend allotment.
    RenewStanding {
        task: u64,
        period: u64,
    },
    /// Root supplies fresh identities for the template batch requested by the core procedure.
    RecurringBatch {
        task: u64,
        period: u64,
        numbers: Box<[u64]>,
    },
    /// Root supplies the fresh identity of the task's own closer (domain/tasks/lifecycle-endings.md, 3).
    CloserBatch {
        task: u64,
        number: u64,
    },
    /// Fenced decision from the owner of one due procedure task.
    Procedure {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        reply_to: ReplyTo,
        task: u64,
        step: u64,
        /// Last message in the prefix offered to this step, or none for an empty inbox.
        read: Option<u64>,
        decision: ProcedureDecision,
    },
    /// Take a checked prefix of the words held for a person.
    TakeWords {
        task: u64,
        through: u64,
    },
    /// Root-authenticated role holder takes an active person task from every role inbox.
    TakePerson {
        reply_to: ReplyTo,
        task: u64,
        person: u64,
    },
    /// The current holder returns a role task to the role inbox.
    HandBackPerson {
        reply_to: ReplyTo,
        task: u64,
        person: u64,
    },
    /// Root-authenticated addressee answers a live person task under its result contract.
    AnswerPerson {
        reply_to: ReplyTo,
        task: u64,
        person: u64,
        result: TaskResult,
    },
    /// Root-authorized bounded proposal and resolved first holder.
    Propose {
        reply_to: ReplyTo,
        proposal: crate::Proposal,
    },
    /// Root-checked current holder resolves a pending proposal after executing an acceptance.
    DecideProposal {
        reply_to: ReplyTo,
        proposer: u64,
        proposal: u64,
        /// Fresh root-issued message for acceptance/rejection, absent for pass.
        message: Option<u64>,
        by: Party,
        decision: crate::ProposalDecision,
    },
    /// Root completes a settings proposal atomically with its revision or stale withdrawal.
    DecideSettingsProposal {
        reply_to: Option<ReplyTo>,
        decision: crate::SettingsDecision,
    },
    /// Proposer withdraws its own pending action before it closes.
    WithdrawProposal {
        reply_to: ReplyTo,
        proposer: u64,
        proposal: u64,
    },
    /// Root routes one pending proposal only from the holder and revision it checked.
    StalledProposal {
        proposer: u64,
        proposal: u64,
        from: crate::ProposalHolder,
        revision: u64,
        holder: crate::ProposalHolder,
    },
    /// Root-checked live ancestor controls a delegate and its subtree.
    Cancel {
        reply_to: ReplyTo,
        by: Party,
        operation: crate::Cancel,
    },
    /// Application-only failure of a live task and cancellation of its subtree (domain/tasks/lifecycle.md, 13).
    Fail {
        reply_to: ReplyTo,
        by: Party,
        operation: crate::Fail,
    },
    /// Root-checked release of a live task.
    Release {
        reply_to: ReplyTo,
        by: Party,
        operation: crate::Release,
    },
    /// Root-checked release of a held procedure for fresh measurement.
    Measure {
        reply_to: ReplyTo,
        by: Party,
        task: u64,
    },
    /// Root-checked amendment of a live delegate, with a fresh commit-order message number.
    Amend {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        /// Ended dependencies and the ended requesters used to judge their reach.
        places: Box<[crate::DependencyPlace]>,
        reply_to: ReplyTo,
        by: Party,
        operation: crate::Amend,
    },
    /// A deployment amendment adjudicated with the standing task's requester.
    AmendStanding {
        reads_project: bool,
        places: Box<[crate::DependencyPlace]>,
        reply_to: ReplyTo,
        by: Party,
        operation: crate::Amend,
        binding: Option<crate::CharterBinding>,
    },
    /// Root-authorized person adoption of one live task, with its reservation moved to that person's pool.
    Move {
        reply_to: ReplyTo,
        person: u64,
        period: u64,
        pool_budget: u64,
        period_budget: u64,
        operation: crate::Move,
    },
    /// Install one root-numbered standing interest for a current task.
    Subscribe {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        reply_to: ReplyTo,
        task: u64,
        subscription: Subscription,
    },
    /// Root-authorized connector topic interest with the same durable task subscription.
    SubscribeTopic {
        reply_to: ReplyTo,
        task: u64,
        subscription: Subscription,
    },
    /// Remove one interest owned by a current task.
    Unsubscribe {
        reply_to: ReplyTo,
        task: u64,
        subscription: u64,
    },
    /// End task watches by reading in trees requested by parties who lost their project role.
    ReadingLost {
        project: u32,
        parties: Box<[u64]>,
    },
    /// Root places a merged state/timer/connector hint in a subscribed inbox.
    Notice {
        task: u64,
        word: Word,
    },
    /// Give two live tasks referenced by the introducer reciprocal references.
    Introduce {
        reply_to: ReplyTo,
        by: u64,
        left: u64,
        right: u64,
    },
    /// Admit authenticated person words to a live chat and wake or relay after their commit.
    /// A run defers a question at its current holding without sending a word.
    Defer {
        reply_to: ReplyTo,
        project: u32,
        task: u64,
        attempt: u32,
        asker: u64,
        question: u64,
        until: crate::DeferUntil,
        words: Box<[u8]>,
        at: Wall,
        bound: Option<Wall>,
        subscription: Option<u64>,
        reads_project: bool,
    },
    Message {
        reply_to: ReplyTo,
        project: u32,
        operation: Message,
    },
    /// Admit a question offered to the addressed task's person (domain/people/README.md, 5).
    PersonQuestion {
        reply_to: ReplyTo,
        project: u32,
        task: u64,
        person: u64,
        word: Word,
    },
    /// Deliver an authenticated inbox answer and its notice in one decision.
    PassQuestion {
        asker: u64,
        question: u64,
        offer: QuestionOffer,
    },
    /// A wait alarm found a link whose target is no longer live.
    RecheckQuestionLinks {
        asker: u64,
    },
    /// Core-admitted answer at a party placement, including a role's holder.
    AnswerOfferedQuestion {
        reply_to: ReplyTo,
        project: u32,
        asker: u64,
        word: Word,
    },
    PersonQuestionAnswer {
        reply_to: ReplyTo,
        project: u32,
        asked: u64,
        person: u64,
        question: u64,
        notice: u64,
        word: Word,
    },
    /// The core admitted an application-made answer as the conversation asked, not as its person.
    ApplicationQuestionAnswer {
        reply_to: ReplyTo,
        project: u32,
        asked: u64,
        question: u64,
        operation: Message,
    },
    /// A person's words whose project standing was admitted by the core; retains that actor.
    AuthorizedMessage {
        reply_to: ReplyTo,
        project: u32,
        operation: Message,
    },
    Talk {
        reply_to: ReplyTo,
        project: u32,
        operation: Message,
    },
    Leave {
        reply_to: ReplyTo,
        project: u32,
        task: u64,
        party: u64,
        maintainer: bool,
    },
    /// Root delivers a just-ended delegate's result to its task requester in
    /// the same decision that archived the delegate.
    DelegateResult {
        task: u64,
        word: Word,
        wake: bool,
    },
    /// Root verified a newly named retained input against its ended store row.
    RememberStub {
        stub: Stub,
    },
    /// Root `SetRoles` preflight: inspect only current person-requested `Waiting`
    /// contexts without mutation; one terminal even before readiness.
    InspectEscalations {
        /// Stage-local root right consumed once by `EscalationsInspected`
        reply_to: ReplyTo,
        /// Root-validated project whose current `Waiting` tasks are inspected.
        project: u32,
    },
    /// Root after successful `ApplyRoles` in the same synchronous decision; emit
    /// existing `EscalationNeeded` for `Waiting` only and one completion.
    RecheckEscalations {
        /// Stage-local root right consumed by `EscalationsRechecked`
        reply_to: ReplyTo,
        /// Same preflight project; rejected/currently unheld tasks stay inert
        project: u32,
    },
    /// Root resolves the just-created routing obligation before commitment;
    /// stale notification changes nothing.
    RoutedEscalation {
        /// Held person chat.
        task: u64,
        /// Positive semantic revision.
        revision: u64,
        /// Root-verified eligible requester or final policy role.
        holder: crate::EscalationHolder,
        entry: u64,
    },
    /// Root has authenticated the current recipient and checked authority;
    /// one `EscalationDecided` terminal follows.
    DecideEscalation {
        /// Root-owned correlation owed one semantic terminal.
        reply_to: ReplyTo,
        task: u64,
        /// Waiting revision, never a root transport receipt.
        revision: u64,
        /// Positive authenticated deciding task or person.
        by: crate::EscalationDecider,
        /// Root-numbered next holder entry on pass only.
        entry: Option<u64>,
        /// Bounded authorized release/reject/pass choice.
        decision: crate::EscalationDecision,
    },
    /// The period source supplied a next boundary; no cadence is inferred.
    /// Update its current ledger, preserve the original opening wall, and ignore stale notices.
    PeriodNext {
        project: u32,
        period: u64,
        next: Option<Wall>,
    },
    /// `Open` one finite monotonic project period after root authorization; emits ledger `Save`
    /// plus `Done`, or one `Refused` with no mutation.
    OpenPeriod {
        /// Root-issued destination owed one `Done` or `Refused` terminal.
        reply_to: ReplyTo,
        project: u32,
        /// Fresh period identity, strictly greater than retained periods for this project.
        period: u64,
        /// Finite root-authorized deployment-unit budget; source capacity is checked before
        /// mutation.
        budget: u64,
    },
    /// Reserve one finite person's pool from its original period after root authorization; emits
    /// both ledger Saves plus `Done`, or `Refused` atomically.
    CarvePool {
        /// Root-issued destination owed one `Done` or `Refused` terminal.
        reply_to: ReplyTo,
        project: u32,
        /// Person whose current role and allotment root authenticated and checked.
        person: u64,
        /// Existing original project period whose available budget is reserved for this pool.
        period: u64,
        /// Complete finite pool budget, atomically reserved from the original period.
        budget: u64,
    },
    /// Post the connector's maximum price in the effect's deciding commit.
    /// Root already checked authority and the current funding balance.
    ChargeEffect {
        funder: Funder,
        maximum: u64,
    },
    /// Change an existing current-period person's pool while preserving reservations and spending.
    ResizePool {
        reply_to: ReplyTo,
        project: u32,
        person: u64,
        period: u64,
        budget: u64,
    },
    /// Change the open period's budget after root authorization, its reservations and
    /// spending kept (domain/authority-budgets.md, 1); emits the ledger's `Save` plus `Done`, or one
    /// `Refused` with no mutation.
    ResizePeriod {
        reply_to: ReplyTo,
        project: u32,
        period: u64,
        budget: u64,
    },
    /// Admit the next contiguous turn, offered inbox read and checked expense delta atomically;
    /// stale turns/attempts and arithmetic failures refuse without debit.
    Turn {
        /// Root-issued destination owed one `TurnAcknowledged` or `Refused` terminal.
        reply_to: ReplyTo,
        /// `Live` task whose claimed attempt and next turn are being admitted.
        task: u64,
        /// Nonzero current attempt fence; stale attempts cannot charge or advance turns.
        attempt: u64,
        /// Exactly the next contiguous nonzero turn in this attempt; root handles exact replay
        /// before this child input.
        turn: u32,
        /// Highest committed inbox message read by this turn; taking is atomic with the charge.
        read: Option<u64>,
        /// Offered messages still in the inbox that this turn refuses.
        refused: Box<[u64]>,
        /// Highest message this exact run was offered by its assignment or committed relay.
        offered: Option<u64>,
        /// Exact unconsumed offers authenticated by root for this attempt, at most `run_inbox`.
        outstanding: Box<[u64]>,
        /// Exact unheard entries named by this attempt's brief, separate from the page.
        holding_offers: Box<[u64]>,
        /// Whole priced attempt expense; tasks posts only the checked delta above `run_spent`
        /// from this attempt's reserved run allowance.
        cumulative: u64,
    },
    /// A run's successful write of its own Now, in the note's saving decision
    /// (jig/docs/design/domain/tasks/standing.md, 6). Stale/nonstanding attempts are ignored.
    NowWritten {
        task: u64,
        attempt: u64,
        line: Box<[u8]>,
    },
    /// Root-validated answer refusals, kept before its activation in the same decision.
    /// Stale attempts or names outside the offered inbox are ignored.
    Refusals {
        task: u64,
        attempt: u64,
        refused: Box<[u64]>,
        offered: Option<u64>,
    },
    /// Create an authorized whole batch and reservations atomically, producing `Made` or
    /// `Refused` plus bounded persistence/lifecycle outputs.
    Make {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        /// Party behind a Delegate; reach and history are theirs, topology remains the creator's
        /// (jig/docs/design/domain/tasks/README.md, 4).
        maker: Option<u64>,
        /// Root-issued destination owed one `Made` or `Refused` terminal for the whole batch.
        reply_to: ReplyTo,
        /// Loaded ended places for a person creator (jig/docs/design/domain/tasks/README.md, 4).
        places: Box<[crate::DependencyPlace]>,
        /// Root-verified creator/requester of every `new` task; task creator and `funding`
        /// ancestry are checked separately.
        creator: Party,
        /// Owned nonempty batch bounded by `Limits::batch`; all graph, payload and reservation
        /// checks precede mutation.
        batch: Box<[New]>,
    },
    /// Make the application's own delegate beneath a task, without a party or a run asking for it
    /// (jig/docs/design/domain/tasks/recipes.md, 4).
    MakeCard(crate::MakingCard),
    MakeApplicationDelegate {
        reads_project: bool,
        task: u64,
        reply_to: ReplyTo,
        batch: Box<[New]>,
    },
    /// Admit the accepted batch of a result-created proposal while its proposer closes.
    MakeResultFollowups {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        /// Destination owed one `Made` or `Refused` terminal for the whole batch.
        reply_to: ReplyTo,
        /// The closing task whose result made this proposal.
        proposer: u64,
        /// Exact still-pending result proposal being accepted in this decision.
        proposal: u64,
        /// Whole authorized batch with its final funding source.
        batch: Box<[New]>,
    },
    /// `Due`-to-`Preparing` admission, producing `Done` or `Refused`.
    Prepare {
        /// Destination owed one `Done` or `Refused` terminal.
        reply_to: ReplyTo,
        /// `Live` `Due` task to enter `Preparing`; other phases refuse without mutation.
        task: u64,
    },
    /// `Preparing`-to-`Claimed` admission with a strictly increasing root attempt, producing `Done`
    /// or `Refused`.
    Claim {
        /// The session verdict prepared at a standing task's wake, committed only by this claim.
        session_end: Option<crate::SessionEnd>,
        /// The prepared run's reasons (jig/docs/design/domain/tasks/messages.md, 6).
        reasons: crate::Reasons,
        /// The kinds its preparation offers (jig/docs/design/domain/tasks/messages.md, 6).
        offered: crate::Reasons,
        /// Destination owed one `Done` or `Refused` terminal.
        reply_to: ReplyTo,
        /// `Live` `Preparing` task whose attempt is being claimed.
        task: u64,
        /// Root-issued nonzero identity strictly greater than the latest claim; success resets
        /// attempt turn/expense baselines.
        attempt: u64,
        /// Whether the prepared run includes an earlier committed transcript.
        resumed: bool,
        /// Why the claim's preparation began fresh with an earlier window.
        fresh: Option<crate::Fresh>,
        /// Root-checked allowance reserved from the task at this claim.
        budget: u64,
        /// Checked main account; success keeps it in this same claim decision.
        account: Option<u32>,
        /// Sources of the prepared agent run; none for a job.
        sources: Option<crate::ClaimSources>,
        /// Complete set of held resources this run will write, in one atomic claim.
        writes: Box<[Name]>,
    },
    /// The host's guide report for the indicated attempt.
    RunGuides {
        task: u64,
        attempt: u64,
        guides: Box<[crate::Guide]>,
    },
    /// A connector has read a lost run's resource afresh; its slot may now be freed.
    ReadAfresh {
        resource: Name,
    },
    /// Claim the writer slot for a connector-owned effect until it settles.
    EffectInFlight {
        reply_to: ReplyTo,
        task: u64,
        resource: Name,
        entry: u64,
    },
    /// A connector-owned effect's terminal frees its matching writer slot.
    EffectSettled {
        resource: Name,
        entry: u64,
        /// The settling outbox's task, when it reports one.
        task: Option<u64>,
    },
    /// Notification changing only the matching `Claimed` attempt to `Running`; absent/stale inputs
    /// are ignored and no reply is owed.
    Started {
        /// `Live` claimed task the root reports as started.
        task: u64,
        /// Matching claimed attempt; absent tasks and stale phases/attempts are ignored.
        attempt: u64,
    },
    /// Admit a root-fenced activation terminal with explicit expense provenance; emits one
    /// `Acknowledged` or `Refused` and atomic resulting saves.
    Activation {
        /// The core verified that the task tree's requester reads its project at admission.
        reads_project: bool,
        /// Destination owed one `Acknowledged` or `Refused` terminal; root delays exposure until
        /// the decision is durable.
        reply_to: ReplyTo,
        /// `Live` task whose activation terminal is admitted.
        task: u64,
        /// Root-fenced current attempt, including a stopped run preserved while held or closing.
        attempt: u64,
        /// Bounded root-supplied activation outcome; tasks normalizes invalid outcomes. A
        /// park/retry need not end the task.
        end: End,
        stopped: crate::RunStop,
        /// Full set of resource names with saved state; absent preserves the previous set.
        saved: Option<Box<[SavedResource]>>,
        /// `Priced` worker cumulative expense or unpriced topology/readiness cause; root owns exact
        /// replay fencing.
        cause: Cause,
    },
    /// Notification pausing only a `Preparing` task; does not consume a failure try and has no
    /// reply.
    /// Preparation became stale or waits for an account/host; return to due without a retry timer.
    PreparationWaiting {
        task: u64,
    },
    /// Pause preparation without spending a try, retaining its reason.
    PreparationPaused {
        task: u64,
        reason: Box<[u8]>,
    },
    /// Count a preparation failure, retaining its reason through backoff and hold.
    PreparationCounted {
        task: u64,
        class: Class,
        reason: Box<[u8]>,
    },
    /// Authorized notification preserving prior state and issuing `Stop` for any live run;
    /// absent tasks and unchanged reasons have no output.
    HoldTask {
        /// `Live` task to hold while retaining its prior phase; a changed reason
        /// replaces the current hold, and advances its revision.
        task: u64,
        /// Authorized or root-classified hold reason; tasks judges no policy here.
        why: Hold,
    },
    /// Connector-classified hold with its exact opaque resource or effect identity.
    HoldFrom {
        task: u64,
        why: Hold,
        source: Box<HoldSource>,
    },
    /// Root notification that prior effects settled; matching `Effects` stages advance.
    EffectsSettled {
        /// Closing task whose prior effects have settled.
        task: u64,
    },
    /// A connector set or cleared a standing write holding's idle bound.
    IdleBound {
        task: u64,
        resource: Name,
        bound: Option<IdleBound>,
    },
    /// A connector kept one failed task's resource for its tree root until that root closes.
    Retained {
        task: u64,
        root: u64,
        holding: Holding,
    },
    /// Root notification after cleanup finishes; matching `Releases` stages advance,
    /// including held prior closing, without lifting a hold.
    Settled {
        /// Task whose root-owned cleanup obligations settled; only `Releases` stages advance,
        /// including preserved closing while held.
        task: u64,
    },
    /// Root selects the next party and numbers the news at the first stall only.
    PersonStallNotice {
        task: u64,
        message: Option<u64>,
        offer: Option<PersonAddress>,
    },
    /// Root projects the clock again for a restored wait whose notice already ran.
    RearmPersonStall {
        task: u64,
        may_pass: bool,
    },
    /// Root numbers each unanswered-question notice once.
    QuestionEndedNotice {
        task: u64,
        notices: Box<[QuestionNotice]>,
    },
    /// Root numbers the reminder for a run that finished before asking.
    QuestionOwedNotice {
        task: u64,
        message: u64,
    },
    /// Core-numbered notice after a park with nothing pending.
    NothingAwaitedNotice {
        task: u64,
        message: u64,
    },
    /// Recheck left-alone parks after routing the change's own wakes.
    RecheckStuck,
    /// A topics connector starts a holding for a live agent task.
    Hold {
        connector: u16,
        task: u64,
        subject: Box<[u8]>,
        generation: u64,
        line: Box<[u8]>,
        wakes: bool,
    },
    /// A topics connector ends its matching generation.
    Settle {
        connector: u16,
        task: u64,
        subject: Box<[u8]>,
        generation: u64,
    },
    /// A topics connector defers a generation on behalf of its holder.
    DeferHolding {
        connector: u16,
        task: u64,
        subject: Box<[u8]>,
        generation: u64,
        attempt: u32,
        until: crate::DeferUntil,
        words: Box<[u8]>,
    },
    /// The holder defers a holding named by its subject.
    DeferSubject {
        reply_to: ReplyTo,
        task: u64,
        subject: Box<[u8]>,
        attempt: u32,
        until: crate::DeferUntil,
        words: Box<[u8]>,
        // A numbered acknowledgement for a reader that does not know this form.
        message: u64,
    },
    /// The core has numbered the deliveries in this decision.
    HoldingEntries {
        task: u64,
        entries: Box<[NumberedEntry]>,
    },
    /// A caller cancels its own unanswered question.
    CancelQuestion {
        reply_to: ReplyTo,
        task: u64,
        question: u64,
    },
    /// Root numbers the notice that a kept task goes on (domain/tasks/lifecycle-endings.md, 1, and domain/tasks/messages.md, 1).
    MetNotice {
        task: u64,
        dependency: u64,
        removed: bool,
        by: Party,
        message: u64,
    },
    /// Admit one `Live`/`Ledger` row during restoring; invalid input permanently fails restoration
    /// with `RestoreRefused`.
    Restore {
        /// One bounded `Live` or `Ledger` row while restoring; `Ended` and
        /// invalid/duplicate rows fail restoration.
        record: Stored,
    },
    /// From the parent, once every record its checks read is restored,
    /// the connectors' among them, and before the store switches
    /// (domain/engine/restart.md): the whole set's checks, its links, stubs,
    /// writers, waits and funders. A broken set fails the start; a
    /// waiter left on a circle of waits is held, its writes landing in
    /// the copy (domain/tasks/holds.md, 7).
    Check,
    /// Replay bounded activations/adoptions/closing outputs after `Check` passed.
    /// Before `Check`, refuses as out of order. Repetition after ready/failed is ignored.
    Restored,
}

/// Tasks-to-root persistence, lifecycle and terminal reply outputs; root groups resulting
/// saves/erases with effects and delays outward replies until durability. (domain/tasks/lifecycle.md).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Request {
    Card(Result<u64, crate::CardRefusal>),
    /// Numbers recorded, and numbers naming none of this task's unrecorded words or answers
    /// (jig/docs/design/domain/tasks/inbox.md, 1).
    WordsRecorded {
        reply_to: ReplyTo,
        task: u64,
        recorded: Box<[u64]>,
        unknown: Box<[u64]>,
    },
    /// Placed hold lifted; count of tasks released from their held phase.
    Lifted {
        reply_to: ReplyTo,
        released: u32,
    },
    /// The selected live agent tasks moved to the newest, and those that could not move.
    MovedToNewest {
        moved: u32,
        stayed: u32,
    },
    /// The last live holder of this settings revision ended in this step.
    Released {
        revision: u32,
    },
    ReleasedProjectCharters {
        project: u32,
        revision: u64,
    },
    /// Nothing was made: the first failed operation and its owner diagnostic.
    CompoundRefused {
        reply_to: ReplyTo,
        at: u32,
        problem: Problem,
    },
    /// A connector-owned procedure task changed; its snapshot belongs to this transition.
    ProcedureNotice {
        connector: u16,
        ask: jig_domain_contract::procedures::Ask,
    },
    /// A notification to a resource connector, with facts from this decision.
    ResourceNotice {
        connector: u16,
        ask: jig_domain_contract::resources::Ask,
    },
    /// Question credits committed by a procedure step, returned to its outcome route.
    ProcedureQuestions {
        questions: Box<[jig_domain_contract::ops::QuestionContext]>,
    },
    /// No part of this procedure step changed task state.
    ProcedureRefused {
        task: u64,
        step: u64,
        problem: Problem,
    },
    /// The complete requested set became held in this commit.
    Taken {
        task: u64,
        holdings: Box<[Holding]>,
    },
    /// A task no longer owns this resource's hold.
    HoldReleased {
        task: u64,
        resource: Name,
    },
    /// This writer took a resource's slot.
    WriterTaken {
        task: u64,
        resource: Name,
        writer: Writer,
    },
    /// This writer freed a resource's slot; restored effects may be known by entry alone.
    WriterFreed {
        task: Option<u64>,
        resource: Name,
        writer: Writer,
    },
    /// One task entered or changed position in a resource's waiting queue.
    Waiting {
        task: u64,
        resource: Name,
        place: u32,
    },
    /// A writer slot was busy; the caller may pause and retry without a failed attempt.
    WriterWaiting {
        reply_to: ReplyTo,
        task: Option<u64>,
        resource: Name,
    },
    /// Terminal for one admitted person-origin goal proposal.
    PersonProposed {
        reply_to: ReplyTo,
        proposal: u64,
    },
    /// Terminal for one person-origin goal decision.
    PersonProposalDecided {
        reply_to: Option<ReplyTo>,
        proposer: u64,
        number: u64,
        outcome: crate::ProposalOutcome,
    },
    /// The core procedure needs one whole root-numbered template batch in this period.
    RecurringDue {
        task: u64,
        period: u64,
        members: u32,
    },
    /// A changed requester tree asks root to recheck the current proposal recipient from the nearest holder.
    ProposalRerouteNeeded {
        proposer: u64,
        proposal: u64,
    },
    /// Root supplies one message number for the elapsed person-task wait.
    PersonStallDue {
        task: u64,
    },
    /// A restored wait with a notice may still have a party to pass up to.
    PersonStallRestored {
        task: u64,
    },
    /// One continuation for each asker whose questions ended unanswered.
    QuestionEndedDue {
        task: u64,
        questions: Box<[u64]>,
    },
    /// Root supplies the next obligation reminder number.
    QuestionOwedDue {
        task: u64,
    },
    /// Number the always-waking notice for an idle result-ended task.
    NothingAwaitedDue {
        task: u64,
    },
    /// Route the change's own wakes before judging the affected parks.
    RecheckStuck,
    /// Number a set of holding entries together before waking the holder.
    HoldingEntriesDue {
        task: u64,
        entries: Box<[HoldingEntry]>,
    },
    /// Notify the owner about this generation in the decision that changed it.
    HoldingNews {
        connector: u16,
        holder: u64,
        subject: Box<[u8]>,
        generation: u64,
        news: jig_domain_contract::topics::HoldingNews,
    },
    /// Make the idle task's closer instead of numbering a notice (domain/tasks/lifecycle-endings.md, 3).
    CloserDue {
        task: u64,
    },
    /// Root supplies one message number for the notice that a kept task goes on (domain/tasks/lifecycle-endings.md, 1, and domain/tasks/messages.md, 1).
    MetDue {
        task: u64,
        dependency: u64,
        removed: bool,
        by: Party,
    },
    /// One nonfinal held decision passed its configured wait.
    EscalationStalled {
        task: u64,
        revision: u64,
        holder: crate::EscalationHolder,
    },
    /// One nonfinal holder's wait bound elapsed; root chooses the next holder.
    ProposalStalled {
        proposer: u64,
        proposal: u64,
        holder: crate::ProposalHolder,
    },
    /// Exact semantic proposal decision terminal for a named call or keyed person request.
    ProposalDecided {
        reply_to: ReplyTo,
        proposer: u64,
        number: u64,
        outcome: crate::ProposalOutcome,
    },
    /// Root allocates a commit-order message number for this subscribed state change.
    Notify {
        task: u64,
        subscription: u64,
        target: u64,
        state: NoticeState,
        words: Box<[u8]>,
    },
    /// Root allocates a commit-order message number for this due timer.
    Timer {
        task: u64,
        subscription: u64,
    },
    /// Root allocates a commit-order message number for this standing turn.
    CadenceDue {
        task: u64,
        turn: Wall,
    },
    /// An ending task releases a connector topic interest in the same decision.
    EndTopic {
        task: u64,
        subscription: u64,
        connector: u16,
    },
    /// Accepted person words; root answers the keyed request after the inbox write commits.
    Sent {
        reply_to: ReplyTo,
        task: u64,
        word: Word,
    },
    /// A holding and its condition committed without a delivery.
    Deferred {
        reply_to: ReplyTo,
        message: u64,
        subject: Option<Box<[u8]>>,
    },
    /// Resolve an unrecoverable outbox entry with the release in one decision.
    ResolveUncertain {
        task: u64,
        entry: u64,
        again: bool,
    },
    /// Root relays this whole committed message through the fleet to the current run.
    Relay {
        task: u64,
        attempt: u64,
        previous: Option<u64>,
        word: Word,
    },
    /// Terminal read-only `SetRoles` preflight; snapshot is owned transient root
    /// context, not retained state.
    EscalationsInspected {
        /// Echoed stage-local right.
        reply_to: ReplyTo,
        /// At most `Limits::tasks` `Waiting` contexts without owned rejection
        /// reasons; only `NotReady` can refuse.
        result: Result<Box<[crate::EscalationContext]>, Refusal>,
    },
    /// Terminal for `RecheckEscalations` after its existing `EscalationNeeded` outputs; root
    /// completes the keyed role flight after routing them.
    EscalationsRechecked {
        /// Echoed stage-local right, consumed once.
        reply_to: ReplyTo,
        /// Success or `NotReady` before any recheck output
        result: Result<(), Refusal>,
    },
    /// Tasks asks root to resolve its new held person chat in this atomic
    /// decision; no outward notice precedes commitment.
    EscalationNeeded {
        /// Bounded held context; root drops it after routing
        context: Box<crate::EscalationContext>,
    },
    /// One semantic decision terminal; root commits accepted child writes,
    /// its history and people's keyed answer together.
    EscalationDecided {
        /// Echoed root correlation, consumed once.
        reply_to: ReplyTo,
        task: u64,
        revision: u64,
        /// Accepted semantic transition or unchanged refusal.
        outcome: crate::EscalationOutcome,
    },
    /// One successful `Make` terminal reporting the complete batch.
    Made {
        /** Original `Make` destination for its one successful terminal reply. */
        reply_to: ReplyTo,
        /** All `new` task numbers in input order, bounded by `Limits::batch`; no partial creation is reported. */
        tasks: Box<[u64]>,
    },
    /// One reply-bearing entrance/lifecycle/financial refusal; no requested mutation was admitted.
    Refused {
        /** Original reply-bearing event destination, consumed once on refusal. */
        reply_to: ReplyTo,
        /** Admission location/reason; requested mutation was not made. */
        problem: Problem,
    },
    /// One successful `funding`, preparation or claim terminal.
    Done {
        /** Original successful `funding`/preparation/claim destination, consumed once. */
        reply_to: ReplyTo,
    },
    /// One activation-terminal reply; durability and exact transport replay proof belong to root.
    Acknowledged {
        /** Original activation-terminal destination; root durability barrier precedes outward acknowledgement. */
        reply_to: ReplyTo,
        /** Task whose lifecycle terminal was admitted or already recorded. */
        task: u64,
        /** Fenced activation attempt. */
        attempt: u64,
        /** New lifecycle admission or existing last-answer identity; exact payload replay is separately verified by root. */
        accepted: Accepted,
        /// The newly admitted terminal parks; an already admitted terminal retains its proof.
        parked: bool,
    },
    /// One newly admitted turn reply; root saves its transcript with the charged task state before
    /// outward acknowledgement.
    TurnAcknowledged {
        /** Original `new`-turn destination; root commits transcript and charged task row together before acknowledging. */
        reply_to: ReplyTo,
        /** Task whose turn and expense delta were admitted. */
        task: u64,
        /** Current claimed attempt identity. */
        attempt: u64,
        /** New contiguous turn committed in task state. */
        turn: u32,
        /** Current charged-turn route emits `Accepted::New`; root owns replay acknowledgement without re-entering this route. */
        accepted: Accepted,
    },
    /// Bounded semantic preparation request to root, not a rendered brief or a raw mutable
    /// task peek.
    Activate {
        /** Owned bounded semantic preparation snapshot; root selects the route and drops the snapshot on claim/failure. */
        context: Box<RunContext>,
    },
    /// Ask root/fleet to stop one exact live attempt; its lifecycle terminal is still owed.
    Stop {
        /** Task whose live activation must be stopped by root/fleet. */
        task: u64,
        /** `Exact` live attempt to stop; its terminal remains owed before closing can advance. */
        attempt: u64,
    },
    /// Ask root/fleet to reconcile a restored claim and highest committed turn.
    Adopt {
        /** `Restored` live task whose claim the root must reconcile with fleet. */
        task: u64,
        /** `Restored` committed attempt identity to adopt; no `new` attempt is minted here. */
        attempt: u64,
        /** Highest committed turn in the restored attempt, supplied for fleet reconciliation. */
        kept: u32,
    },
    /// Ask root to settle prior effects, then return `EffectsSettled`; emitted only
    /// after delegates and funded allocations settle.
    Close {
        /** Task whose delegates/financial allocations have settled and root closing obligations must finish. */
        task: u64,
        /** Bounded pending final ending; root uses it to plan cleanup after effect settlement. */
        ending: Ending,
    },
    /// Ask root to release this task's resources after prior effects settle.
    Release {
        task: u64,
        ending: Ending,
    },
    /// One newly ended requester-identified notification emitted with the ended record and exact
    /// financial posting; current root exposes person result notices, with no task-requester inbox
    /// route or child delivery credit.
    Ended {
        /** Task removed from the live arena and saved as a retained ended row. */
        task: u64,
        /** Requester identifying this notification; the parent routes person result notices. */
        requester: Party,
        /** Bounded final result/reason; emitted with ended/funder writes in one root decision. */
        ending: Ending,
        /** Whether the delegate result can wake the requester as usual. */
        wake: bool,
        /** The result overrides the agent requester's wake policy. */
        forced: bool,
    },
    /// Owned persistence output for the parent's current atomic decision.
    Save {
        /** Owned row joining the root's atomic decision; not an `IO` submission or a durable acknowledgement by itself. */
        record: Stored,
    },
    /// Logical-row removal for the parent's current atomic decision.
    Erase {
        /** Row removal joining the same atomic decision as related saves and outputs. */
        key: Key,
    },
    /// Terminal startup failure; this instance cannot become ready through more
    /// `Restore`/`Restored` inputs.
    RestoreRefused {
        /** Terminal startup validation failure; this domain instance remains unready. */
        problem: Problem,
    },
}

/// Root's expense provenance for a lifecycle terminal; tasks owns authentic delta/accounting
/// admission while root owns exact transport replay proofs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cause {
    /// Worker terminal with authentic cumulative expense: preflight lifecycle and eventual
    /// financial arithmetic before admitting the `new` delta together.
    Priced {
        /// Authentic whole attempt expense, monotonic relative to `run_spent` and preflighted
        /// against eventual funding-chain representability.
        cumulative: u64,
    },
    /// Loss, fleet refusal or invalid-answer normalization supplied by root; performs lifecycle
    /// admission without charging and still owes one terminal reply.
    Unpriced,
    /// The core cancelled a waiting attempt at a turn boundary.
    Parked { cumulative: Option<u64> },
}

/// Current connector access, independent of the resource's hold kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceAccess {
    /// Owned or participating writes can be checked against grants.
    Writable,
    /// Reads remain available, but writes are forbidden.
    Context,
    /// Neither effects nor holds are available.
    Unavailable,
}

/// The generic inbox inputs consumed by a connector procedure (domain/tasks/messages.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProcedureInput {
    News,
    Result(ResultKind),
}

/// Classify the message for inbox admission, activity and batching.
#[must_use]
pub fn message_family(kind: &MessageKind) -> MessageFamily {
    match kind {
        MessageKind::Words => MessageFamily::Spoken(Spoken::Words),
        MessageKind::Question => MessageFamily::Spoken(Spoken::Question),
        MessageKind::Answer { question } => MessageFamily::Spoken(Spoken::Answer { question: *question }),
        MessageKind::Notice { subscription, target, state } => {
            MessageFamily::Hint(Hint::Notice { subscription: *subscription, target: *target, state: *state })
        }
        MessageKind::Timer { subscription } => MessageFamily::Hint(Hint::Timer { subscription: *subscription }),
        MessageKind::Cadence { .. } => MessageFamily::Hint(Hint::Cadence),
        MessageKind::News { subscription, class } => {
            MessageFamily::Hint(Hint::News { subscription: *subscription, class: *class })
        }
        MessageKind::PersonStalled { .. } => MessageFamily::Slot(Slot::PersonStalled),
        MessageKind::Amendment { .. } => MessageFamily::Separate(Separate::Amendment),
        MessageKind::FinishRequested { .. } => MessageFamily::Separate(Separate::FinishRequested),
        MessageKind::Met { .. } => MessageFamily::Separate(Separate::Met),
        MessageKind::NothingAwaited => MessageFamily::Separate(Separate::NothingAwaited),
        MessageKind::Result(_) => MessageFamily::Result,
        MessageKind::EffectNotMade { .. } => MessageFamily::Slot(Slot::EffectNotMade),
        MessageKind::SettingsDecision { .. } => MessageFamily::Slot(Slot::SettingsDecision),
        MessageKind::ProposalDecision { .. } => MessageFamily::Slot(Slot::ProposalDecision),
        MessageKind::QuestionAnswered { .. } => MessageFamily::Slot(Slot::QuestionAnswered),
        MessageKind::QuestionOwed => MessageFamily::Slot(Slot::QuestionOwed),
        MessageKind::QuestionEnded { .. } => MessageFamily::Slot(Slot::QuestionEnded),
        MessageKind::Escalation { .. }
        | MessageKind::Proposal { .. }
        | MessageKind::DeferralMet { .. }
        | MessageKind::QuestionReminder { .. }
        | MessageKind::PassedQuestion { .. }
        | MessageKind::PassedAnswer { .. }
        | MessageKind::Holding
        | MessageKind::HoldingReminder
        | MessageKind::HoldingMet => MessageFamily::Virtual,
    }
}

/// Select connector news and delegate results from a procedure's inbox.
#[must_use]
pub fn procedure_input(kind: MessageKind) -> Option<ProcedureInput> {
    match kind {
        MessageKind::News { .. } => Some(ProcedureInput::News),
        MessageKind::Result(result) => Some(ProcedureInput::Result(result)),
        MessageKind::Escalation { .. }
        | MessageKind::Proposal { .. }
        | MessageKind::DeferralMet { .. }
        | MessageKind::QuestionReminder { .. }
        | MessageKind::PassedQuestion { .. }
        | MessageKind::PassedAnswer { .. }
        | MessageKind::SettingsDecision { .. }
        | MessageKind::ProposalDecision { .. }
        | MessageKind::EffectNotMade { .. }
        | MessageKind::Words
        | MessageKind::Met { .. }
        | MessageKind::FinishRequested { .. }
        | MessageKind::Amendment { .. }
        | MessageKind::Question
        | MessageKind::Answer { .. }
        | MessageKind::Notice { .. }
        | MessageKind::QuestionAnswered { .. }
        | MessageKind::QuestionOwed
        | MessageKind::NothingAwaited
        | MessageKind::QuestionEnded { .. }
        | MessageKind::Timer { .. }
        | MessageKind::Cadence { .. }
        | MessageKind::PersonStalled { .. }
        | MessageKind::Holding
        | MessageKind::HoldingReminder
        | MessageKind::HoldingMet => None,
    }
}

/// Whether this message asks an agent to finish (domain/hosts/README.md, section 7).
#[must_use]
pub fn finish_requested(word: &Word) -> bool {
    message_family(&word.kind) == MessageFamily::Separate(Separate::FinishRequested)
}

/// Bytes taken from inbox word room, including an approval result's opaque state.
/// Raised lines have their own byte bound within each kept result slot.
#[must_use]
pub fn word_payload_bytes(word: &Word) -> Option<usize> {
    match word.kind.result() {
        Some(ResultKind::Approved { state, words_present }) => {
            if !words_present && !word.words.is_empty() {
                return None;
            }
            state.len().checked_add(word.words.len())
        }
        Some(ResultKind::Verdict { fields, .. }) => crate::verdict::fields_bytes(fields)?.checked_add(word.words.len()),
        Some(
            ResultKind::Job
            | ResultKind::NoChange { .. }
            | ResultKind::Report { .. }
            | ResultKind::Change { .. }
            | ResultKind::Failed
            | ResultKind::Cancelled,
        )
        | None => Some(word.words.len()),
    }
}

pub(crate) const fn valid_hold(hold: Hold) -> bool {
    match hold {
        Hold::Dependency(task) => task != 0,
        Hold::Placed { hold } => hold != 0,
        Hold::Uncertain { entry } => entry != 0,
        Hold::PoolLost { pool } => pool != 0,
        Hold::Exceeded(_)
        | Hold::Failures(_)
        | Hold::Stalled
        | Hold::Stopped
        | Hold::Drift
        | Hold::ResourceUnavailable
        | Hold::ResourceAccess
        | Hold::Effects
        | Hold::EffectFailed
        | Hold::Budget
        | Hold::Deadline
        | Hold::HoldsWaited
        | Hold::Procedure
        | Hold::Circle
        | Hold::Waited => true,
    }
}
