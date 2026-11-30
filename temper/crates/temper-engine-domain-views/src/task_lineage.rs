//! The root-first milestone and the child below it (temper/docs/design/client/forge/parts.md, 3).
use jig_domain_core::Core;
use jig_domain_tasks::{self as tasks, TaskRecord};

pub(crate) struct Lineage {
    child: u64,
    pub(crate) milestone: Option<(u64, u64)>,
}

impl Lineage {
    pub(crate) fn new(task: u64) -> Self {
        Self { child: task, milestone: None }
    }

    pub(crate) fn visit(&mut self, parent: u64, milestone: bool) {
        // Walking toward the root, the last milestone seen is the first root-first.
        if milestone {
            self.milestone = Some((parent, self.child));
        }
        self.child = parent;
    }
}

pub(crate) fn requester(row: &TaskRecord) -> Option<u64> {
    match row.requester {
        tasks::Party::Task(parent) => Some(parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    }
}

pub(crate) fn live(core: &Core, task: u64) -> Option<&TaskRecord> {
    let row = core.tasks.task(task)?;
    match row.phase {
        tasks::Phase::Ended(_) => None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
            Some(row)
        }
    }
}
