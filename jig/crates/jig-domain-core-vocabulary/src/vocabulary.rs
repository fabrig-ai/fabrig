//! The core's vocabulary toward its root (`domain/engine/vocabulary.md`, section 1).

pub use crate::engine::store::Write;
pub use jig_domain_contract::ops::Carried;
pub use jig_domain_contract::resources::{HoldingsNeed, HoldingsRefusal};

use crate::waits::Figures;
use crate::{CallKey, CallPart, RunCharter};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_brief as brief;
use jig_domain_contract::ops;
use jig_domain_fleet as fleet;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::Token;

/// The root's assembled, worker assignment.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Assignment {
    pub live: crate::LiveAsk,
    /// Ordered sections selected by the brief child, typed until protocol routing.
    pub brief: Box<[jig_domain_brief::GatherPlaced]>,
    /// The conversation's first attempt, shared by its resumes.
    pub conversation: u64,
    /// Claimed task and activation fence.
    pub task: u64,
    pub attempt: u64,
    /// Charter and task-specific policy and contract.
    pub charter: u32,
    pub run: Box<RunCharter>,
    /// Whole words and prior committed conversation offered to the worker.
    pub messages: Box<[tasks::Word]>,
    pub transcript: Box<[Box<[u8]>]>,
    pub parts: Box<[jig_domain_link::KeptPart]>,
    pub answered: Box<[crate::Settled]>,
    /// The selected account and application credential grants.
    pub grants: Box<[jig_domain_link::Grant]>,
}

/// A run claimed with all its workspace parts, before the root takes them
/// (`domain/engine/preparation.md`, 5).
#[derive(Hash, Debug)]
pub struct Claimed {
    pub task: u64,
    pub attempt: u64,
    pub project: u32,
    pub workspace: Box<[jig_domain_contract::parts::PartRef]>,
    pub in_work: bool,
    pub requester: tasks::Party,
    pub run: ClaimedRun,
}

/// Executor and result shape: an agent names its charter and contract in its
/// assignment; a job names its application kind and job contract's result bound.
#[derive(Hash, Debug)]
pub enum ClaimedRun {
    Agent {
        assignment: Box<Assignment>,
        saved: Box<[tasks::SavedResource]>,
        /// The typed parts of `assignment.answered`, in the same order.
        settled_parts: Box<[(CallKey, CallPart)]>,
        /// Prior call decisions whose host answers have not been rendered and kept.
        unrendered: Box<[(CallKey, CallPart)]>,
        kinds: fleet::Kinds,
        version: fleet::Version,
    },
    Job {
        kind: jig_domain_link::JobKind,
        spec: Box<[u8]>,
        deadline: skein_lib::Duration,
        result: u32,
        grants: Box<[jig_domain_link::Grant]>,
    },
}

/// Why an unkeyed watch was not admitted (`client/domain/contract/watches.md`, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WatchRefusal {
    /// Its sign-in is absent or expired.
    SignedOut,
    /// Its party may not see the subject.
    NotAllowed,
    /// No live watch subject exists by that name.
    Unknown,
    /// The configured watch or document bound is full.
    Busy,
}

/// Limits of the core's child routes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub retention: RetentionLimits,
    pub waits: Figures,
    pub public: PublicIndexLimits,
    /// The most hand-offs one core decision routes, sibling continuations included: the
    /// bound of every drain within a step (skein's programming-model.md, 3 "Bounded"; 4.5).
    pub routes: u32,
    pub settings: crate::settings::Limits,
    /// Configured templates and overrides per project policy.
    pub templates: u32,
    /// Store map bytes at or above which new party work is refused (protocol/store/growth.md, 1.2).
    pub fill_mark: u64,
    /// Number of numbered connectors retained by the core.
    pub connectors: u32,
    /// Bytes retained for one task's resumable transcript tail.
    pub resume_bytes: u32,
    /// Owned bytes of the configured run policy and its model alternatives.
    pub run_bytes: u32,
    /// Maximum encoded mutable policy row the application journal accepts.
    pub policy_bytes: u64,
    /// Bound on an ended person escalation rejection reason.
    pub escalation_reason_bytes: u32,
    /// Concurrent authenticated read loads, including retained result reads.
    pub load_slots: u32,
    /// Maximum owned bytes brought by one authenticated store read.
    pub load_bytes: u64,
    /// Named call replay and in-flight route slots.
    pub call_records: u32,
    /// Total bytes of a retained opaque call name, tool name and settled answer.
    pub call_answer_bytes: u32,
    /// The task hub's finite work.
    pub tasks: tasks::Limits,
    /// Policy tables and authority payload bounds owned by the core.
    pub authority: authority::Limits,
    /// Parties and their requests.
    pub people: people::Limits,
    /// Host slots and attempts.
    pub fleet: fleet::Limits,
    /// Brief gathering.
    pub brief: brief::Limits,
    /// Maximum fragments when rendering a core-owned brief section.
    pub brief_parts: u32,
    /// Core-owned section budgets; connector budgets stay with their owner.
    pub brief_core_budgets: CoreBriefBudgets,
    /// Secret-free account lifetimes.
    pub accounts: accounts::Limits,
    /// Scoped notes and their pages.
    pub notes: notes::Limits,
    /// Typed document construction bounds and served versions.
    pub documents: crate::documents::DocumentLimits,
    /// Live view streams.
    pub views: views::Limits,
}

/// Ended work's horizons (jig/docs/design/protocol/store/retention.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RetentionLimits {
    pub turns: skein_lib::Duration,
    pub records: skein_lib::Duration,
    pub summaries: skein_lib::Duration,
}

/// Public index bounds (jig/docs/design/domain/people/public-reading.md, 9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PublicIndexLimits {
    pub goals: u16,
    pub ended: u16,
    pub lines: u16,
    pub depth: u16,
}
impl PublicIndexLimits {
    pub const OFF: Self = Self { goals: 0, ended: 0, lines: 0, depth: 0 };
}

/// Budgets for the core's own brief sections.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CoreBriefBudgets {
    /// Transcript tail text in a fresh run's brief.
    pub tail: u32,
    pub task: u32,
    pub dependencies: u32,
    pub attempts: u32,
    pub plan: u32,
    /// Maximum note index text in one brief.
    pub notes: u32,
    /// Whole preferences of the run's requester (domain/engine/briefs.md, 2.1).
    pub preferences: u32,
    /// A standing task's Now body (domain/tasks/standing.md, 6).
    pub now: u32,
    /// A task's connector holdings (domain/engine/briefs.md, 1.5).
    pub holdings: u32,
}

impl CoreBriefBudgets {
    pub const HOLDINGS_BYTES: u32 = 4096;
}

/// A value an act names by its digest, kept only while the core decides.
#[derive(Hash, Debug, PartialEq, Eq)]
pub enum Carrying {
    Key(Carried),
    Settings(Box<crate::settings::Change>),
    Proposed(Box<crate::settings::Proposed>),
    Model(crate::settings::catalogue::ModelAct),
    Application {
        owner: Token,
        carried: Option<Carried>,
        /// Task numbers read by the connector, bounded by `tasks.references`.
        named_tasks: Box<[u64]>,
    },
}

/// One engine-tool family and any condition the authority check needs.
#[derive(Hash, Debug)]
pub enum ToolKind {
    Settings,
    /// An application's asking tool, decided by the asking family alone.
    Ask,
    Delegate,
    Message {
        target: u64,
    },
    /// A reference granted only to answer this question.
    AnswerQuestion {
        target: u64,
        question: u64,
    },
    /// A reference granted only to defer this question at its current holder.
    DeferHolding,
    DeferQuestion {
        target: u64,
        question: u64,
    },
    /// The message family alone, without a reference to another task.
    MarkRead,
    Control,
    Decide,
    Propose,
    Subscribe,
    Effect,
    Note {
        scope: notes::Scope,
    },
    Recall {
        by: notes::Recall,
    },
    Read,
}

/// A tool's family without the operands used to check it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToolFamily {
    Settings,
    Ask,
    Delegate,
    Message,
    Control,
    Decide,
    Propose,
    Subscribe,
    Effect,
    Note,
    Recall,
    Read,
}

impl ToolKind {
    #[must_use]
    pub const fn family(&self) -> ToolFamily {
        match self {
            Self::Settings => ToolFamily::Settings,
            Self::Ask => ToolFamily::Ask,
            Self::Delegate => ToolFamily::Delegate,
            Self::Message { .. }
            | Self::AnswerQuestion { .. }
            | Self::DeferQuestion { .. }
            | Self::DeferHolding
            | Self::MarkRead => ToolFamily::Message,
            Self::Control => ToolFamily::Control,
            Self::Decide => ToolFamily::Decide,
            Self::Propose => ToolFamily::Propose,
            Self::Subscribe => ToolFamily::Subscribe,
            Self::Effect => ToolFamily::Effect,
            Self::Note { .. } => ToolFamily::Note,
            Self::Recall { .. } => ToolFamily::Recall,
            Self::Read => ToolFamily::Read,
        }
    }
}

/// One due engine timer, classed before root admission (programming-model.md, 7.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    /// Begin preparation for the next eligible due task.
    Activate,
    /// Sign-in and retained keyed-answer expiration, and paced project summaries.
    People,
    /// Bounds of a task's own waits.
    WaitBounds,
    /// Task deadlines and standing work.
    Tasks,
    /// Missing batch reports reach their bound (domain/tasks/holds.md, 2).
    Resources,
    /// Host, call and attempt deadlines.
    Fleet,
    /// Brief gathering deadline.
    Brief,
    /// Account refresh or retry.
    Account,
    /// Ended work's serialized retention pass (protocol/store/retention.md, 5).
    Retention,
    /// Effect answers whose absolute wall deadline has passed.
    Answers,
    /// Resume ready work once no other admitted timer is due.
    Advance,
}

#[doc(hidden)]
pub fn act_new_work(act: &ops::Act) -> bool {
    // Delegation can continue a batch whose input words were loaded by a connector.
    if let ops::Actor::Run { .. } = act.by
        && let [ops::Op::Create { batch: ops::Batch::Tasks(_) }] = act.ops.as_slice()
    {
        return false;
    }
    true
}

#[doc(hidden)]
pub fn account_new_work(event: &accounts::Event) -> bool {
    match event {
        accounts::Event::Want
        | accounts::Event::Change { .. }
        | accounts::Event::Credential { .. }
        | accounts::Event::SignIn { .. }
        | accounts::Event::SignOut { .. } => true,
        accounts::Event::ForgetProject { .. }
        | accounts::Event::Restore { .. }
        | accounts::Event::UsageRead { .. }
        | accounts::Event::Usage { .. }
        | accounts::Event::ProgramSaid { .. }
        | accounts::Event::ProgramTargets { .. }
        | accounts::Event::ProgramSignedOut { .. }
        | accounts::Event::Component(..)
        | accounts::Event::Unauthorized { .. }
        | accounts::Event::Limited { .. }
        | accounts::Event::Refused { .. }
        | accounts::Event::RunFailed { .. }
        | accounts::Event::Visited { .. }
        | accounts::Event::Finishing { .. }
        | accounts::Event::FinishRefused { .. }
        | accounts::Event::SignedIn { .. }
        | accounts::Event::SignInFailed { .. }
        | accounts::Event::SignedOut { .. }
        | accounts::Event::Withdrawn { .. }
        | accounts::Event::Opened { .. }
        | accounts::Event::NotOurs { .. }
        | accounts::Event::Adopted { .. }
        | accounts::Event::Listed { .. }
        | accounts::Event::ListFailed { .. }
        | accounts::Event::Close => false,
    }
}

impl Timer {
    /// Whether firing starts new work rather than advancing admitted work
    /// (programming-model.md, 7.1). Tasks also starts standing work.
    #[must_use]
    pub const fn new_work(self) -> bool {
        match self {
            Self::Activate | Self::Tasks | Self::WaitBounds => true,
            Self::People
            | Self::Fleet
            | Self::Brief
            | Self::Account
            | Self::Retention
            | Self::Resources
            | Self::Answers
            | Self::Advance => false,
        }
    }
}

impl Timer {
    /// Whether the core pauses this child timer while the service stops.
    #[must_use]
    pub fn waits_while_stopping(self) -> bool {
        waits(self)
    }
}

pub fn waits(timer: Timer) -> bool {
    match timer {
        Timer::Activate
        | Timer::People
        | Timer::WaitBounds
        | Timer::Tasks
        | Timer::Fleet
        | Timer::Brief
        | Timer::Retention
        | Timer::Advance => true,
        Timer::Account | Timer::Resources | Timer::Answers => false,
    }
}

#[cfg(test)]
mod admission_tests {
    use super::Timer;

    #[test]
    fn only_the_tasks_timer_starts_work() {
        for (timer, new) in [
            (Timer::People, false),
            (Timer::Fleet, false),
            (Timer::Brief, false),
            (Timer::Account, false),
            (Timer::Tasks, true),
        ] {
            assert_eq!(timer.new_work(), new, "the timer's work fixes its admission");
        }
    }
}
