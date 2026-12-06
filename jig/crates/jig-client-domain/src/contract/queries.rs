//! The fixed task query and the single task line (client/domain/contract/documents.md, 1, and client/domain/contract/reads.md, 1.1).
use super::{Budget, Chip, Count, Cursor, PhaseCounts, Requester, TaskFlags};
use alloc::boxed::Box;
use skein_lib::Wall;
/// A query's order; ties go by task number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryOrder {
    Number,
    Changed,
    Activity,
    Priority,
    Ended,
}
/// The selected phase class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhaseClass {
    Working,
    Waiting,
    Held,
    Closing,
    Ended,
}
/// The selected executor kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Job tasks: jig/docs/design/client/domain/contract/documents.md, 7.
pub enum ExecutorKind {
    Agent,
    Procedure,
    Person,
    Job,
}
/// A conjunction of fixed keys with an owner-supplied order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskQuery {
    pub project: Option<u32>,
    pub requester: Option<Requester>,
    pub root: Option<u64>,
    pub parent: Option<u64>,
    pub label: Option<u32>,
    pub phase: Option<PhaseClass>,
    pub executor: Option<ExecutorKind>,
    pub tracked: Option<bool>,
    /// Select only tasks that root a declared recipe set.
    pub work_roots: bool,
    pub order: QueryOrder,
    /// At most four parts, in row-answer order.
    pub parts: skein_lib::List<super::PartAsk>,
}
/// The party an entry waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Whom {
    Person(u64),
    Role { project: u32, role: u32 },
}
/// The kind of the oldest waiting entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitedFor {
    Question,
    Words,
    Proposal,
    Escalation,
    PersonTask,
}
/// The task's wait, supplied by its owner.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WaitsOn {
    /// Its oldest unanswered question to its requester (domain/engine/views.md, 3).
    Question {
        number: u64,
    },
    Dependencies {
        pending: skein_lib::List<u64>,
        count: u32,
    },
    Party {
        whom: Whom,
        entries: u32,
        task: u64,
        kind: WaitedFor,
    },
    Delegates,
    News,
    Nothing,
}
/// A conversation's read position and unread count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConversationRead {
    pub seen: u64,
    pub unread: Count,
}
/// One task's facts, shared by every list of tasks.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskLine {
    pub chip: Chip,
    pub project: u32,
    pub requester: Requester,
    pub tracked: Option<u32>,
    pub label: u32,
    pub flags: TaskFlags,
    pub changed: Wall,
    pub last_activity: Wall,
    pub ended_at: Option<Wall>,
    pub budget: Budget,
    pub waits_on: WaitsOn,
    /// The engine's first wait, which may belong to a descendant.
    pub wait: Option<super::Wait>,
    pub nearest: Option<super::Nearest>,
    pub phases: PhaseCounts,
    /// Direct delegates ended done (jig/docs/design/client/domain/contract/documents.md, 1).
    pub delegates_done: u32,
    /// Direct delegates live or ended, cancelled ones left out.
    pub delegates_total: u32,
    pub held_below: u32,
    pub conversation: Option<ConversationRead>,
    pub parts: skein_lib::List<super::RowPart>,
    pub work: u64,
    pub recipe: Option<Box<[u8]>>,
    pub recipes: Option<super::WorkRecipes>,
    /// Built from the retained summary after the full task record was erased.
    pub summary_only: bool,
}

/// A query's ended index, or no index for its keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EndedGroup {
    Rows { rows: skein_lib::List<TaskLine>, after: Option<Cursor>, cut: bool },
    None,
}
/// One query page's independent live and ended groups.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskPage {
    pub live: skein_lib::List<TaskLine>,
    pub live_after: Option<Cursor>,
    pub ended_mark: u64,
    pub ended: EndedGroup,
}
