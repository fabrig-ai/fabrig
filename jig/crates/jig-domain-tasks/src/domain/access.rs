//! Access-relevant changes to the task numbers the parent is observing.
use super::Domain;
use crate::{Phase, TaskRecord};
use skein_lib::Set;

#[derive(Hash, Debug)]
pub(crate) struct Changes {
    observed: Set<u64>,
    changed: Set<u64>,
}

impl Changes {
    pub(super) const fn new() -> Self {
        Self { observed: Set::with_capacity(0), changed: Set::with_capacity(0) }
    }

    pub(super) fn saved(&mut self, before: Option<&TaskRecord>, row: &TaskRecord) {
        let moved = match before {
            Some(before) => {
                before.project != row.project
                    || ended(&before.phase) != ended(&row.phase)
                    || (row.project == 0 && before.funder != row.funder)
            }
            None => true,
        };
        if moved {
            self.touch(row.number);
        }
    }

    pub(crate) fn touch(&mut self, number: u64) {
        if self.observed.contains(&number) {
            let _added = self.changed.insert(number).expect("only observed task access can change");
        }
    }
}

fn ended(phase: &Phase) -> bool {
    match phase {
        Phase::Ended(_) => true,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } => false,
    }
}

impl Domain {
    /// Observe access changes to a task number, including one not live yet.
    /// The parent supplies the bound on its concurrent interests.
    pub fn observe_access(&mut self, number: u64, bound: u32) {
        if self.access.observed.capacity() < bound {
            self.access.observed.raise(bound);
            self.access.changed.raise(bound);
        }
        let _added = self.access.observed.insert(number).expect("bounded parent task interests");
    }

    /// Stop observing a task number, forgetting any pending change to it.
    pub fn forget_access(&mut self, number: u64) {
        self.access.observed.remove(&number);
        self.access.changed.remove(&number);
    }

    /// Number of distinct task numbers observed by the parent.
    #[must_use]
    pub fn observed_access(&self) -> u32 {
        self.access.observed.len()
    }

    /// Observed numbers whose live membership, project or payer may have changed.
    #[must_use]
    pub const fn access_changes(&self) -> &Set<u64> {
        &self.access.changed
    }

    /// Acknowledge the changes after the parent has selected their dependents.
    pub fn clear_access_changes(&mut self) {
        self.access.changed = Set::with_capacity(self.access.changed.capacity());
    }
}
