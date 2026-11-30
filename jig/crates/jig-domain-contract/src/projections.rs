//! Goal projection feeds and durable rows (jig/docs/design/domain/connectors.md, 2).

use crate::effects::OutboxOutcome;
use crate::ops::{Change, Endings, Executor, Numbers, Party, Phase};
use alloc::boxed::Box;
use skein_lib::Wall;

/// In-process goal facts beside a projection feed.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionGoalContext {
    pub executor: Executor,
    pub phase: Phase,
    pub phase_since: Wall,
    pub ended_delegates: Endings,
    pub numbers: Numbers,
}

/// Current tracked-goal facts, independent of executable authority and inboxes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionGoal {
    pub number: u64,
    pub project: u32,
    pub priority: u32,
    pub words: Box<[u8]>,
    pub phase: Phase,
}

impl ProjectionGoal {
    /// Copy the changing facts without copying the words.
    #[must_use]
    pub fn hot(&self) -> ProjectionGoalHot {
        let Self { number, project, priority, words: _, phase } = self;
        ProjectionGoalHot { number: *number, project: *project, priority: *priority, phase: phase.clone() }
    }

    /// Place every goal field in its durable part.
    #[must_use]
    pub fn split(self) -> (ProjectionGoalHot, Box<[u8]>) {
        let Self { number, project, priority, words, phase } = self;
        (ProjectionGoalHot { number, project, priority, phase }, words)
    }
}

/// One task in the whole bounded tree, including tasks that already ended.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionTask {
    pub number: u64,
    pub requester: Party,
    pub words: Box<[u8]>,
    pub phase: Phase,
}

impl ProjectionTask {
    /// Copy the changing facts without copying the words.
    #[must_use]
    pub fn hot(&self) -> ProjectionTaskHot {
        let Self { number, requester, words: _, phase } = self;
        ProjectionTaskHot { number: *number, requester: *requester, phase: phase.clone() }
    }

    /// Place every plan task field in its durable part.
    #[must_use]
    pub fn split(self) -> (ProjectionTaskHot, Box<[u8]>) {
        let Self { number, requester, words, phase } = self;
        (ProjectionTaskHot { number, requester, phase }, words)
    }
}

/// The goal's changing facts, without its words (protocol/store/parts.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionGoalHot {
    pub number: u64,
    pub project: u32,
    pub priority: u32,
    pub phase: Phase,
}

impl ProjectionGoalHot {
    /// Assemble the whole goal handed to the feed.
    #[must_use]
    pub fn join(self, words: Box<[u8]>) -> ProjectionGoal {
        let Self { number, project, priority, phase } = self;
        ProjectionGoal { number, project, priority, words, phase }
    }
}

/// The plan task's changing facts, without its words (protocol/store/parts.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionTaskHot {
    pub number: u64,
    pub requester: Party,
    pub phase: Phase,
}

impl ProjectionTaskHot {
    /// Assemble the whole plan task handed to the feed.
    #[must_use]
    pub fn join(self, words: Box<[u8]>) -> ProjectionTask {
        let Self { number, requester, phase } = self;
        ProjectionTask { number, requester, words, phase }
    }
}

/// Stable identity from the task's lifecycle or semantic history family.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MilestoneId {
    /// A lifecycle transition, independently numbered by the task hub.
    Lifecycle { task: u64, position: u64 },
    /// A semantic change under its immutable task revision.
    Revision { task: u64, revision: u64 },
}

/// One newly recorded milestone; lifecycle details or semantic reason travel together.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionMilestone {
    pub identity: MilestoneId,
    pub phase: Option<Phase>,
    pub change: Option<Change>,
    pub words: Box<[u8]>,
}

/// One connector handoff, with the whole plan and milestones since its last feed.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectionFeed {
    pub goal: ProjectionGoal,
    pub plan: Box<[ProjectionTask]>,
    pub milestones: Box<[ProjectionMilestone]>,
    pub closing: bool,
}

/// Ordered durable projection families: header before its plan and pending history.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ProjectionKey {
    /// A goal's feed metadata and final settlement cohort.
    Goal(u64),
    /// One task retained in the complete plan.
    Task { goal: u64, task: u64 },
    /// One unread lifecycle milestone.
    Lifecycle { goal: u64, task: u64, position: u64 },
    /// One unread semantic history milestone.
    Revision { goal: u64, task: u64, revision: u64 },
    /// The tracked goal's words.
    GoalWords(u64),
    /// One plan task's words.
    TaskWords { goal: u64, task: u64 },
}

/// One bounded row of a projection; the whole tree is never one journal row.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProjectionRecord {
    /// Feed metadata, retained through the last closing settlement.
    GoalHot { goal: ProjectionGoalHot, pending: Box<[u16]>, changed: bool, fed_at: Option<u64> },
    /// One current task in the bounded tree.
    TaskHot { goal: u64, task: ProjectionTaskHot },
    /// History recorded since the last feed.
    Milestone { goal: u64, milestone: ProjectionMilestone },
    /// The goal's words; `task` equals `goal`.
    GoalWords { goal: u64, task: u64, words: Box<[u8]> },
    /// One plan task's words.
    TaskWords { goal: u64, task: u64, words: Box<[u8]> },
}

impl ProjectionRecord {
    /// The fixed-size address of this bounded row.
    #[must_use]
    pub fn key(&self) -> ProjectionKey {
        match self {
            Self::GoalHot { goal, .. } => ProjectionKey::Goal(goal.number),
            Self::TaskHot { goal, task } => ProjectionKey::Task { goal: *goal, task: task.number },
            Self::Milestone { goal, milestone } => milestone_key(*goal, milestone.identity),
            Self::GoalWords { goal, task, .. } => {
                assert_eq!(goal, task, "goal words identify the goal");
                ProjectionKey::GoalWords(*goal)
            }
            Self::TaskWords { goal, task, .. } => ProjectionKey::TaskWords { goal: *goal, task: *task },
        }
    }
}

#[must_use]
pub fn milestone_key(goal: u64, identity: MilestoneId) -> ProjectionKey {
    match identity {
        MilestoneId::Lifecycle { task, position } => ProjectionKey::Lifecycle { goal, task, position },
        MilestoneId::Revision { task, revision } => ProjectionKey::Revision { goal, task, revision },
    }
}

/// What the engine asks of a connector that projects goals.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Operation that ends later: project the goal's state, plan and milestones, answered by `Up::Settled`.
    Project {
        feed: Box<ProjectionFeed>,
        /// The goal at the end of this decision; absent if it was already gone.
        context: Option<Box<ProjectionGoalContext>>,
    },
    /// Notification: forget the goal's projection after its closing writes settled; no answer.
    Forget { goal: u64 },
}

/// A projection connector's settlements and outbox outcomes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// The goal's final projection write settled, or the project has no home here.
    Settled { goal: u64 },
    /// Unasked: a projection's outbox outcome, independent of any task or call.
    Outbox { entry: u64, outcome: OutboxOutcome },
}
