//! Child timers and deployment headers (jig/docs/design/domain/engine/vocabulary.md, 1.1 and jig/docs/design/domain/engine/restart.md).
use crate::{Core, Record, Timer};
use skein_lib::{Duration, Time, Wall};

impl Core {
    /// Earliest child alarm at the supplied clocks. Paused stopping timers wait.
    #[must_use]
    pub fn next_deadline(&self, now: Time, wall: Wall) -> Option<Time> {
        self.deadline(now, wall, true)
    }

    /// First due timer in activation, people, wait bounds, tasks, reports, fleet, brief, account, retention and answers order.
    #[must_use]
    pub fn due(&self, now: Time, wall: Wall) -> Option<Timer> {
        self.due_timer(now, wall, true)
    }

    /// Earliest alarm that advances admitted work while new inputs are held.
    #[must_use]
    pub fn next_finishing_deadline(&self, now: Time, wall: Wall) -> Option<Time> {
        self.deadline(now, wall, false)
    }

    /// First due timer that advances admitted work while new inputs are held.
    #[must_use]
    pub fn finishing_due(&self, now: Time, wall: Wall) -> Option<Timer> {
        self.due_timer(now, wall, false)
    }

    fn deadlines(&self, now: Time, wall: Wall) -> [(Timer, Option<Time>); 9] {
        let saved = match self.people.next_wall_expiry() {
            Some(expiry) if self.people.ready() => {
                Some(now.saturating_add(Duration::from_nanos(expiry.as_nanos().saturating_sub(wall.as_nanos()))))
            }
            Some(_) | None => None,
        };
        let answers = if self.ready() {
            match self.effect_deadline() {
                Some(deadline) => {
                    Some(now.saturating_add(Duration::from_nanos(deadline.as_nanos().saturating_sub(wall.as_nanos()))))
                }
                None => None,
            }
        } else {
            None
        };
        [
            (Timer::People, earliest(self.people.next_deadline(), saved)),
            (Timer::WaitBounds, self.wait_alarms.next(now, wall)),
            (Timer::Tasks, self.tasks.next_deadline()),
            (Timer::Resources, crate::effects::resources::next_deadline(self)),
            (Timer::Fleet, self.fleet.next_deadline()),
            (Timer::Brief, self.brief.next_deadline()),
            (Timer::Account, self.accounts.next_deadline()),
            (
                Timer::Retention,
                if self.ready() && self.start_opened() && !self.settling { self.erasures.deadline() } else { None },
            ),
            (Timer::Answers, answers),
        ]
    }

    fn deadline(&self, now: Time, wall: Wall, new_work: bool) -> Option<Time> {
        let mut next = None;
        for (timer, deadline) in self.deadlines(now, wall) {
            if self.timer_runs(timer, new_work) {
                next = earliest(next, deadline);
            }
        }
        // Activation can only contribute `now`; it cannot improve an earlier alarm.
        if let Some(deadline) = next
            && deadline <= now
        {
            return next;
        }
        earliest(next, self.activation_deadline(now, wall, new_work))
    }

    fn due_timer(&self, now: Time, wall: Wall, new_work: bool) -> Option<Timer> {
        if self.activation_deadline(now, wall, new_work).is_some() {
            return Some(Timer::Activate);
        }
        self.ordinary_due(now, wall, new_work)
    }

    pub(crate) fn due_deferring_activation(&self, now: Time, wall: Wall, new_work: bool) -> Option<Timer> {
        let timer = self.ordinary_due(now, wall, new_work)?;
        // When no ordinary timer is due, there is nothing for activation to precede.
        if self.activation_deadline(now, wall, new_work).is_some() { None } else { Some(timer) }
    }

    fn ordinary_due(&self, now: Time, wall: Wall, new_work: bool) -> Option<Timer> {
        for (timer, deadline) in self.deadlines(now, wall) {
            if self.timer_runs(timer, new_work)
                && let Some(deadline) = deadline
                && deadline <= now
            {
                return Some(timer);
            }
        }
        None
    }

    fn activation_deadline(&self, now: Time, wall: Wall, new_work: bool) -> Option<Time> {
        if self.timer_runs(Timer::Activate, new_work) && self.due_ready(now, wall) { Some(now) } else { None }
    }

    fn timer_runs(&self, timer: Timer, new_work: bool) -> bool {
        !self.inspection_timer_withheld(timer) && (!timer.new_work() || (self.start_opened() && new_work))
    }

    /// The deployment row this decision writes, if any (domain/engine/decisions.md, 1.4).
    #[must_use]
    pub fn decision_header(&mut self, wrote: bool) -> Option<Record> {
        let marked = core::mem::replace(&mut self.ended_groups.changed, false);
        if wrote || marked || self.counters.dirty() { Some(self.counters.commit_record()) } else { None }
    }
}

fn earliest(left: Option<Time>, right: Option<Time>) -> Option<Time> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, None) => left,
        (None, right) => right,
    }
}
