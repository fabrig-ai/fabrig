//! Fixed query keys and one bounded live scan per document (domain/engine/views.md, 2).
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).

use super::{Cursor, DocumentLimits, ExecutorKind, TaskLine};
use jig_domain_tasks as tasks;
use skein_lib::List;

/// Lifecycle class selected by a task query.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PhaseClass {
    Working,
    Waiting,
    Held,
    Closing,
    Ended,
}
/// Direction is fixed; every tie goes by ascending task number.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QueryOrder {
    Number,
    Changed,
    Activity,
    Priority,
    Ended,
}
/// Fixed conjunctive keys; an absent key matches every value.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskQuery {
    pub project: Option<u32>,
    pub requester: Option<tasks::Party>,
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
    pub parts: List<super::PartAsk>,
}
/// The keys a joined ended record or summary can answer without ancestry.
/// The store selects with these and the engine rechecks before making a line
/// (jig/docs/design/protocol/store/loads.md, 3).
#[derive(Debug)]
pub struct EndedKeys {
    project: u32,
    label: u32,
    requester: tasks::Party,
    executor: tasks::Executor,
    tracked: bool,
    number: u64,
    work: u64,
}

impl EndedKeys {
    #[must_use]
    pub fn record(owner: &tasks::TaskRecord) -> Option<Self> {
        let tasks::Phase::Ended(_) = owner.phase else { return None };
        Some(Self {
            project: owner.project,
            label: owner.label,
            requester: owner.requester,
            executor: owner.executor(),
            tracked: owner.tracked.is_some(),
            number: owner.number,
            work: owner.work,
        })
    }

    #[must_use]
    pub const fn summary(owner: &tasks::TaskSummary) -> Self {
        Self {
            project: owner.project,
            label: owner.label,
            requester: owner.requester,
            executor: owner.executor,
            tracked: owner.tracked.is_some(),
            number: owner.number,
            work: owner.work,
        }
    }

    #[must_use]
    pub fn keeps(&self, query: &TaskQuery) -> bool {
        (query.phase.is_none() || query.phase == Some(PhaseClass::Ended))
            && (query.project.is_none() || query.project == Some(self.project))
            && (query.label.is_none() || query.label == Some(self.label))
            && (query.requester.is_none() || query.requester == Some(self.requester))
            && (query.executor.is_none() || query.executor == Some(super::small::executor_kind(self.executor)))
            && (query.tracked.is_none() || query.tracked == Some(self.tracked))
            && (match query.parent {
                Some(parent) => self.requester == tasks::Party::Task(parent),
                None => true,
            })
            && matches_work(query, self.number, self.work)
    }
}

#[must_use]
pub const fn matches_work(query: &TaskQuery, number: u64, work: u64) -> bool {
    !query.work_roots || (work != 0 && work == number)
}

#[must_use]
pub fn matches_root(query: &TaskQuery, root: u64) -> bool {
    query.root.is_none() || query.root == Some(root)
}

/// A bounded window over a query's live group.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Lines {
    pub query: TaskQuery,
    pub lines: List<TaskLine>,
    pub next: Option<Cursor>,
    pub ended_mark: u64,
    pub live_tail: Option<[u8; 32]>,
}

#[must_use]
pub fn document_bound(limits: &DocumentLimits) -> Option<u64> {
    List::<TaskLine>::price(limits.rows)?.checked_add(u64::from(limits.rows).checked_mul(line_heap_bound(limits)?)?)
}

/// The heap owned by a task line before a connector fills any part slots.
#[must_use]
pub(crate) fn line_heap_bound(limits: &DocumentLimits) -> Option<u64> {
    super::chip_heap_bound(limits)?
        .checked_add(List::<u64>::price(limits.lines)?)?
        .checked_add(super::task_tree::work_heap_bound()?)
}
