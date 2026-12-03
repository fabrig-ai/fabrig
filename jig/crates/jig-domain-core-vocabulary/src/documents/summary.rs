//! A whole project's live task census (jig/docs/design/domain/engine/views.md, 7).

use crate::{Limits, people::Whom};
use alloc::boxed::Box;
use skein_lib::{List, Wall};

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
    pub groups: List<SummaryGroup>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SummaryName {
    pub name: Box<[u8]>,
    pub count: u32,
    pub mark: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SummaryGroup {
    pub held: bool,
    pub on: SummaryOn,
    pub count: u32,
    pub oldest: Wall,
}

/// The group key's order after the held flag; persons precede roles within Whom.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SummaryOn {
    Whom(Whom),
    SignOff,
    Other,
}

/// Every entry of either list accounts for at least one of the project's live tasks.
#[must_use]
pub fn summary_task_bound(limits: &Limits) -> u32 {
    limits.tasks.tasks.min(limits.tasks.project_tasks)
}

#[must_use]
pub fn heap_bound(limits: &Limits) -> Option<u64> {
    let tasks = summary_task_bound(limits);
    List::<SummaryName>::price(tasks)?
        .checked_add(List::<SummaryGroup>::price(tasks)?)?
        .checked_add(u64::from(tasks).checked_mul(u64::from(NAME_BYTES))?)
}
