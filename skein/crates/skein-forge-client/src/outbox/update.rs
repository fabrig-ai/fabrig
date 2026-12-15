//! Looking for a late update (skein/docs/design/forge/client-effects.md, 1.5).
use super::{Duration, Entry, Env, Limits, Phase, State, Time, Writing, api};
use alloc::boxed::Box;

#[derive(Hash, Debug)]
pub(super) struct Look {
    pub(super) head: Option<Box<[u8]>>,
    pub(super) before_deadline: bool,
    /// A wait after a successful find not found, not a read failure's backoff.
    pub(super) waiting: Option<Time>,
    interval: Duration,
    reported_uncertain: bool,
    /// A hint arriving during a proof may be newer than the pull it read.
    hinted: Option<Time>,
}
impl Look {
    pub(super) fn new(limits: &Limits) -> Look {
        Look {
            head: None,
            before_deadline: false,
            waiting: None,
            interval: limits.hinted.min(limits.poll),
            reported_uncertain: false,
            hinted: None,
        }
    }
    pub(super) fn reset(&mut self, limits: &Limits) {
        self.interval = limits.hinted.min(limits.poll);
        self.hinted = None;
    }
    pub(super) fn report_uncertain(&mut self) -> bool {
        !core::mem::replace(&mut self.reported_uncertain, true)
    }
    pub(super) fn next(&mut self, env: &Env<Limits>, left: Duration) -> Time {
        let at = env.now.saturating_add(left.min(self.interval).min(env.limits.poll));
        self.interval = self.interval.saturating_mul(2).min(env.limits.poll);
        let at = match self.hinted.take() {
            Some(hinted) => at.min(hinted.max(env.now)),
            None => at,
        };
        self.waiting = Some(at);
        at
    }
    pub(super) fn retry(&mut self, entry: &Entry, phase: Phase) -> Phase {
        self.hinted = None;
        match phase {
            Phase::Ancestry { .. } => super::find(entry),
            Phase::Clock
            | Phase::Check
            | Phase::CheckBase { .. }
            | Phase::Make
            | Phase::Queued
            | Phase::Find { .. }
            | Phase::DispatchRuns { .. }
            | Phase::AfterUpdate
            | Phase::AfterMerge { .. } => phase,
        }
    }
}

pub(super) fn hint(w: &mut Writing, change: &api::Change, at: Time) -> Option<Phase> {
    let look = w.update.as_mut()?;
    let matches = match change {
        api::Change::Item(number) => w.lane.number == Some(*number),
        api::Change::Branch(branch) | api::Change::BranchMoved { branch, .. } => {
            look.head.as_deref() == Some(branch.as_ref())
        }
        api::Change::Commit(_) => false,
    };
    if !matches {
        return None;
    }
    match w.state {
        State::Waiting(Phase::Find { .. }) => {
            if let Some(waiting) = look.waiting
                && at < waiting
            {
                look.waiting = Some(at);
                Some(super::find(&w.entry))
            } else {
                None
            }
        }
        State::Due(Phase::Ancestry { .. })
        | State::Busy(Phase::Find { .. } | Phase::Ancestry { .. } | Phase::AfterUpdate) => {
            look.hinted = Some(match look.hinted {
                Some(hinted) => hinted.min(at),
                None => at,
            });
            None
        }
        State::Due(_) | State::Busy(_) | State::Waiting(_) => None,
    }
}
