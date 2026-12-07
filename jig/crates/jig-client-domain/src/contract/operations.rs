//! Operations admitted in order and committed together; client/domain/contract/requests.md, 4.
use super::{Amendment, Revision, Text};
use alloc::boxed::Box;
use skein_lib::Duration;
/// Each operation names its compound's project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    Message { project: u32, task: u64, words: Text },
    Amend { project: u32, task: u64, revision: Option<Revision>, change: Box<Amendment>, reason: Text },
    Cancel { project: u32, task: u64, reason: Text, grace: Option<Duration> },
    Release { project: u32, task: u64, revision: Revision, again: Option<bool> },
    Stop { project: u32, task: u64, reason: Text },
    Move { project: u32, task: u64, reason: Text },
}
/// Why the request is malformed; its refusal names the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Malformed {
    Running,
    Settings(super::MalformedSettings),
    SettingsUnchanged,
    ProjectMismatch,
    TwoAsAllowed,
    ConversationNotAgent,
    Cycle,
    ProposedAsAllowed,
    EndedBy,
    Cadence,
    Name(NameRule),
}

/// The name rule that failed (domain/model.md, 6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameRule {
    Empty,
    Long,
    Control,
    Space,
    Digits,
    Character,
    Reserved,
}

/// A dependency names a place in this batch or an existing task.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TaskRef {
    Member(u32),
    Task(u64),
}
/// The result a new task owes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NewContract {
    Report { words: u32 },
    Verdict { choices: skein_lib::List<super::VerdictChoice> },
    Change { connector: u16, kind: u16, words: u32 },
}
/// A named authority budget, or an amount resolved by the engine.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NewBudget {
    Named,
    AsAllowed { cap: Option<u64> },
}
/// The request deadline retained until admission or acceptance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NewDeadline {
    Named,
    Span(Duration),
}
/// A task's retention after it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Retention {
    Kept,
    ForgottenOnceRead,
}
/// Independent flags carried to task admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskFlags {
    pub conversation: bool,
    pub listed: bool,
    pub retention: Retention,
    pub ended_by: EndedBy,
}
/// A connector's resource named after the task (protocol/configuration-templates.md, 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Symbol {
    pub connector: u16,
    pub symbol: u16,
}
/// The phase and fixed period of a standing task’s turns (domain/tasks/cadence.md, 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cadence {
    pub anchor: skein_lib::Wall,
    pub period: Duration,
}

impl Cadence {
    /// Whether the period is within the inclusive range of one hour to 366 days.
    #[must_use]
    pub fn valid(self) -> bool {
        self.period >= Duration::from_secs(3_600) && self.period <= Duration::from_secs(31_622_400)
    }
}

/// A batch member, including grants named after it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NewTask {
    pub symbols: skein_lib::List<Symbol>,
    pub executor: super::Executor,
    pub spec: super::Specification,
    pub contract: NewContract,
    pub authority: super::Authority,
    pub budget: NewBudget,
    pub deadline: NewDeadline,
    pub wake: Option<super::WakePolicy>,
    pub dependencies: skein_lib::List<TaskRef>,
    pub named: skein_lib::List<super::Grant>,
    pub tracked: Option<u32>,
    pub label: u32,
    pub flags: TaskFlags,
    /// The task's LLM choice; `None` is its charter's default.
    pub llm: Option<super::LlmChoice>,
    pub cadence: Option<Cadence>,
}
/// The engine's resolved budget for one task of a created batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreatedGiven {
    pub task: u64,
    pub amount: u64,
}

/// A party's explicitly proposed batch or amendment.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProposeAction {
    Settings(super::ProposeSettings),
    Batch { tasks: skein_lib::List<NewTask> },
    Amendment { task: u64, revision: Revision, change: Box<Amendment> },
}

/// The immutable authority that may end a task (domain/tasks/lifecycle-endings.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EndedBy {
    /// Its run's judged result ends it.
    Result,
    /// Only its requester ends it; a run's raw finish parks it (5.8).
    Requester,
    /// A named procedure closes an agent task (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
    Closer(Closer),
    /// A standing agent task ends only by cancel (jig/docs/design/domain/tasks/standing.md, 2).
    Standing,
}

/// The procedure named to close a task (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Closer {
    pub connector: u16,
    pub code: u32,
}
