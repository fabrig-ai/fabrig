//! A whole project's live task census (jig/docs/design/domain/engine/views.md, 7).

use crate::Limits;
use alloc::boxed::Box;
use skein_lib::List;

pub use jig_domain_contract::recipes::NAME_BYTES;

/// The deployment's startup map has at most this many entries.
pub const AGENT_KIND_MARKS: u32 = 256;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AgentKindMark {
    pub name: Box<[u8]>,
    pub mark: u8,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectSummary {
    pub names: List<SummaryName>,
    pub queued: u32,
    pub idle: u32,
    pub waiting: u32,
    pub closing: u32,
    pub paused: u32,
    pub stuck: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SummaryName {
    pub name: Box<[u8]>,
    pub count: u32,
    pub mark: u8,
}

/// Each name accounts for at least one of the project's live tasks.
#[must_use]
pub fn summary_task_bound(limits: &Limits) -> u32 {
    limits.tasks.tasks.min(limits.tasks.project_tasks)
}

#[must_use]
pub fn heap_bound(limits: &Limits) -> Option<u64> {
    let tasks = summary_task_bound(limits);
    List::<SummaryName>::price(tasks)?.checked_add(u64::from(tasks).checked_mul(u64::from(NAME_BYTES))?)
}
