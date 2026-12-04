//! Resource names, roles and holdings (jig/docs/design/domain/connectors.md, 2).

use crate::ops::{Executor, Hold, HoldSource, Refusal, RunContext, Spec};
use crate::requests::NamedTask;
use alloc::boxed::Box;
use skein_lib::{Duration, ReplyTo, Token};

/// What one adopted resource permits this project to do.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceRole {
    /// The deployment owns the resource.
    Owned,
    /// It writes as a participant of a shared resource.
    Participant,
    /// It may read, but may not write.
    Context,
    /// It is known but unavailable.
    Unavailable,
}

/// How a named resource is held while a task uses it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoldKind {
    /// No task hold is needed.
    Shared,
    /// One task holds the resource at a time.
    Exclusive { wait: bool },
    /// At most the current number of slots may be held.
    Pooled { slots: u32, wait: bool },
}

/// A connector resource name opaque to the tasks hub (domain/tasks/holds.md, 1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Name {
    /// Connector number assigned by the application's root.
    pub connector: u16,
    /// Literal path segments with no connector-specific interpretation here.
    pub path: Box<[Box<[u8]>]>,
}

/// One resource a task needs before it may become active.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Holding {
    /// Exclusive write resource and its connector-defined kind.
    Write { resource: Name, kind: u16, idle_bound: Option<IdleBound> },
    /// Counted pool resource and its connector-defined kind.
    Slot { pool: Name, kind: u16 },
}

/// When jig holds this resource's idle holder (jig/docs/design/domain/tasks/holds.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct IdleBound {
    /// A nonzero duration of uninterrupted idle time.
    pub span: Duration,
    /// UTF-8 words after the idle timestamp, at most 482 bytes.
    pub words: Box<[u8]>,
}

/// Whether a busy resource refuses admission or queues its next holder.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Taken {
    /// Refuse a batch needing this resource and name its holder.
    Refuses,
    /// Admit the task with no holds until the complete set is free.
    Waits,
}

/// Connector-configured admission rule for one resource kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rule {
    /// The connector orders writes itself; no task hold is taken.
    Shared,
    /// One task holds the resource.
    Exclusive { taken: Taken },
    /// Up to the connector's current number of slots hold the pool.
    Pooled { taken: Taken },
}

/// One connector's declared resource kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ResourceKind {
    pub kind: u16,
    pub hold: Rule,
}

/// Why a connector refuses a member's holdings (domain/tasks/holds.md, 1 and 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoldingsRefusal {
    /// The member names a symbol this connector does not offer it.
    Symbol { symbol: u16 },
    /// The member would write a resource this task holds, outside its subtree.
    Held { holder: u64 },
}

/// One member's concrete identity passed to a connector for its own holdings.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldingsNeed {
    pub project: u32,
    pub root: u64,
    pub number: u64,
    pub executor: Executor,
    pub spec: Spec,
    pub tracked: bool,
    /// The parent followed by its task requesters up to and including the root; empty for a root member.
    pub parent_lineage: Box<[u64]>,
    /// This connector's symbols of the member, in the member's order.
    pub symbols: Box<[u16]>,
}

/// A connector resource on which a run left state for its next activation.
/// The path is opaque to tasks and ordered by literal segment bytes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SavedResource {
    pub connector: u16,
    pub path: Box<[Box<[u8]>]>,
}

/// The one writer of an exclusively held resource (domain/tasks/holds.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Writer {
    /// A claimed agent run, fenced by its attempt.
    Run { task: u64, attempt: u64 },
    /// A connector-owned outbox effect.
    Effect { entry: u64 },
}

/// The reason a connector's account holds a task.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskHold {
    pub why: Hold,
    pub entry: Option<u64>,
    pub words: Box<[u8]>,
}

/// The standing hold a fenced take expects to replace.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoldFence {
    Unheld,
    Revision(u64),
}

/// Why a fenced take could not change the task's hold.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskHoldRefusal {
    Placed,
    /// The task is closing or no longer live.
    Closed,
    /// The task does not have the hold the fence expected.
    Stale,
}

/// What the engine asks of a resource connector.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Notification: a task was erased and its names need not be kept; no answer.
    Unname { task: u64 },
    /// Notification: a task took a write hold under this outbox entry; no answer.
    Hold { task: u64, resource: Name, entry: u64, context: Box<RunContext> },
    /// Notification: a task took a hold without an outbox entry; no answer.
    HoldTaken { task: u64, resource: Name, context: Box<RunContext> },
    /// Notification: a task declared a write holding it has not yet taken; no answer.
    HoldClaimed { task: u64, resource: Name, context: Box<RunContext> },
    /// Notification: a holder or claimant's recipes, phase, placement (`placed`,
    /// `placed_person`) or closer moved, once per task and connector; no answer.
    HolderMoved { task: u64, context: Box<RunContext> },
    /// A task in the holder’s work changed; `via` is the direct delegate on its line.
    HolderWorkMoved { holder: u64, via: u64, task: u64 },
    /// Notification: a task released a taken hold or an untaken claim; no answer.
    HoldReleased { task: u64, resource: Name },
    /// Same-step answer to `Up::TaskContexts`, in the batch's order. The batch limit is
    /// `limits.tasks.references`, with a minimum of one during this connector's restoration.
    /// A batch over the limit yields no rows.
    TaskContexts { request: Token, tasks: Box<[NamedTask]> },
    /// Notification: a hold from this connector's account began or moved (`Some`),
    /// or ended at this revision (`None`). A restored hold is told as begun.
    TaskHold { task: u64, project: u32, revision: u64, held: Option<TaskHold> },
    /// Notification: a fenced take did not change the task's hold.
    TaskHoldRefused { task: u64, why: TaskHoldRefusal },
    /// Notification: a writer took the slot. A restored effect is identified by its entry alone.
    WriterTaken { task: Option<u64>, resource: Name, writer: Writer },
    /// Notification: a writer freed the slot. A restored effect may be identified by its entry alone.
    WriterFreed { task: Option<u64>, resource: Name, writer: Writer },
    /// Notification: the fleet handed on this answer; keep what its part says the run left.
    Left { task: u64, attempt: u64, part: Token },
    /// Notification: the fleet dropped this answer; forget its part.
    Forget { part: Token },
    /// Notification: a fenced attempt was lost; its named writes need fresh reads.
    Lost { task: u64, attempt: u64, resources: Box<[Name]> },
    /// Judgement: which holdings a task needs, answered by `Up::Holdings`.
    Holdings {
        request: Token,
        project: u32,
        root: u64,
        number: u64,
        executor: Executor,
        spec: Spec,
        /// The numeric parameters kept with the member’s work, separate from its spec.
        work_numbers: crate::recipes::Parameters,
        tracked: bool,
        /// The parent followed by its task requesters up to and including the root; empty for a root member.
        parent_lineage: Box<[u64]>,
        /// This connector's symbols of the member, in the member's order.
        symbols: Box<[u16]>,
    },
    /// Judgement: holdings for a named delegate batch, answered by `Up::DelegateHoldings`.
    DelegateHoldings { request: Token, from: u64, members: Box<[HoldingsNeed]> },
    /// Judgement: holdings for a procedure's delegate batch, answered by `Up::ProcedureHoldings`.
    ProcedureHoldings { request: Token, task: u64, step: u64, members: Box<[HoldingsNeed]> },
    /// Notification: a repair was refused; no answer.
    RepairRefused { repair: Option<u64>, number: u64, why: Refusal },
    /// Notification: a delegation was refused; no answer.
    DelegateRefused { task: Option<u64> },
}

/// A resource connector's holdings answers and observations.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// The task's holdings, or their refusal.
    Holdings { request: Token, holdings: Option<Box<[Holding]>>, refused: Option<HoldingsRefusal> },
    /// Batch holdings in member order, or their refusal.
    DelegateHoldings { request: Token, holdings: Option<Box<[Box<[Holding]>]>>, refused: Option<HoldingsRefusal> },
    /// Procedure batch holdings in member order, or their refusal.
    ProcedureHoldings { request: Token, holdings: Option<Box<[Box<[Holding]>]>>, refused: Option<HoldingsRefusal> },
    /// Consult live tasks during this connector's restoration. Outside restoration each row
    /// has no context. Answered by `Ask::TaskContexts`.
    TaskContexts { request: Token, tasks: Box<[u64]> },
    /// Unasked: a resource's role and hold kind.
    Resource { project: u32, name: Name, role: ResourceRole, hold: HoldKind },
    /// Set or clear the idle bound on this connector's standing write holding.
    IdleBound { task: u64, resource: Name, bound: Option<IdleBound> },
    /// Unasked: a pool's slot count.
    PoolSlots { name: Name, slots: u32 },
    /// Unasked: a task's resource drifted.
    Drift { task: u64, resource: Name },
    /// Unasked: a resource was read afresh after a lost attempt.
    ReadAfresh { resource: Name },
    /// Hold a task, optionally attributing the hold to a source. `None` leaves the take unfenced.
    Hold { task: u64, why: Hold, source: Option<Box<HoldSource>>, fence: Option<HoldFence> },
    /// Keep a failed task's holding with its root.
    Retained { task: u64, root: u64, holding: Holding },
    /// Take the resource's writer slot for an outbox entry.
    Writer { reply: ReplyTo, task: u64, resource: Name, entry: u64 },
    /// Free the slot if it is held by this outbox entry.
    WriterFreed { resource: Name, entry: u64 },
}
