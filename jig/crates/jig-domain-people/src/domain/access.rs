//! Loss of access facts the parent is observing.
use super::Domain;
use skein_lib::{Deadlines, Set, Wall};

/// A sign-in's membership or a party's membership of a roster.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Access {
    SignIn(u64),
    Role { project: u32, party: u64 },
}

#[derive(Hash, Debug)]
pub(super) struct Changes {
    observed: Set<Access>,
    changed: Set<Access>,
}

impl Changes {
    pub(super) const fn new() -> Self {
        Self { observed: Set::with_capacity(0), changed: Set::with_capacity(0) }
    }

    pub(super) fn lost(&mut self, access: Access) {
        if self.observed.contains(&access) {
            let _added = self.changed.insert(access).expect("only observed access can change");
        }
    }
}

impl Domain {
    /// Observe a fact until the parent no longer depends on it. The parent
    /// supplies the bound on concurrent interests, including absent facts.
    pub fn observe_access(&mut self, access: Access, bound: u32) {
        if self.access.observed.capacity() < bound {
            self.access.observed.raise(bound);
            self.access.changed.raise(bound);
        }
        let _added = self.access.observed.insert(access).expect("bounded parent access interests");
    }

    /// Stop observing this fact and forget a pending change to it.
    pub fn forget_access(&mut self, access: Access) {
        self.access.observed.remove(&access);
        self.access.changed.remove(&access);
    }

    /// Number of distinct access facts observed by the parent.
    #[must_use]
    pub fn observed_access(&self) -> u32 {
        self.access.observed.len()
    }

    /// Observed facts whose membership may have been lost since acknowledgement.
    #[must_use]
    pub const fn access_changes(&self) -> &Set<Access> {
        &self.access.changed
    }

    /// Acknowledge the changes after the parent has selected their dependents.
    pub fn clear_access_changes(&mut self) {
        self.access.changed = Set::with_capacity(self.access.changed.capacity());
    }

    /// Sign-in alarms in monotonic deadline order, without expiring any.
    #[must_use]
    pub const fn sign_in_deadlines(&self) -> &Deadlines<u64> {
        &self.alarms
    }

    /// Saved sign-in expiries in wall-time order, without expiring any.
    #[must_use]
    pub const fn sign_in_expiries(&self) -> &Set<(Wall, u64)> {
        &self.expiries
    }
}
