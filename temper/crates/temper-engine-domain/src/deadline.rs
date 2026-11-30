//! Child timers available to the root's fire pass, on the injected clock.
use crate::{Domain, Limits, domain::timer_admit};
use jig_domain_core::engine;
use skein_lib::{Duration, Env, Time, Wall};

impl Domain {
    /// Earliest participating child timer, including wall timers mapped to
    /// monotonic time. Stopped roots have no policy timer left to fire.
    #[must_use]
    pub fn next_deadline(&self, env: &Env<Limits>) -> Option<Time> {
        self.deadline(env, true)
    }

    pub(crate) fn deadline(&self, env: &Env<Limits>, with_engine: bool) -> Option<Time> {
        if self.journal.stopped() || self.start_stop().is_some() {
            return None;
        }
        let report = if self.engine.core().stopping() || self.settling.active() {
            None
        } else {
            match &self.start_report {
                Some(clock) => Some(clock.deadline()),
                None => None,
            }
        };
        if !self.start_runtime() {
            return report;
        }
        let mut next = report;
        if with_engine {
            next =
                earliest(next, engine::next_deadline(&self.engine, env.now, env.wall, timer_admit(self, &env.limits)));
        }
        if self.engine.core().stopping() {
            return next;
        }
        if self.ready() && !self.engine.core().settling() {
            if self.has_milestone_restore() {
                next = earliest(next, Some(env.now));
            }
            next = earliest(next, wall_deadline(self.forge.copy_idle_deadline(), env.now, env.wall));
            next = earliest(
                next,
                wall_deadline(crate::route::forge_route::landing_refusal_deadline(self), env.now, env.wall),
            );
        }
        if self.ready() || self.settling.active() {
            next = earliest(next, self.forge.next_deadline());
            next = earliest(next, wall_deadline(self.forge.next_wall_deadline(), env.now, env.wall));
        }
        if self.ready() && !self.engine.core().settling() {
            next = earliest(next, wall_deadline(self.calendar.next_start(), env.now, env.wall));
            next = earliest(next, wall_deadline(self.trials.next_due(), env.now, env.wall));
        }
        next
    }
}
fn earliest(left: Option<Time>, right: Option<Time>) -> Option<Time> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, None) => left,
        (None, right) => right,
    }
}
fn wall_deadline(deadline: Option<Wall>, now: Time, wall: Wall) -> Option<Time> {
    let deadline = deadline?;
    let span = Duration::from_nanos(deadline.as_nanos().saturating_sub(wall.as_nanos()));
    Some(now.saturating_add(span))
}

#[cfg(test)]
mod tests {
    use super::wall_deadline;
    use skein_lib::{Time, Wall};
    #[test]
    fn wall_timers_keep_their_span_and_expired_ones_are_due_now() {
        let now = Time::from_nanos(10);
        let wall = Wall::from_nanos(100);
        for (deadline, expected) in [
            (None, None),
            (Some(Wall::from_nanos(105)), Some(Time::from_nanos(15))),
            (Some(Wall::from_nanos(100)), Some(Time::from_nanos(10))),
            (Some(Wall::from_nanos(99)), Some(Time::from_nanos(10))),
        ] {
            assert_eq!(wall_deadline(deadline, now, wall), expected);
        }
    }
}
