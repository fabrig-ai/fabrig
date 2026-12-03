//! Child timers and deployment headers (jig/docs/design/domain/engine/vocabulary.md, 1.1 and jig/docs/design/domain/engine/restart.md).
use crate::{Core, Record, Timer};
use skein_lib::{Duration, Time, Wall};

// Selection order, not chronological order. Activation is examined first.
const CHILD_TIMERS: [Timer; 9] = [
    Timer::People,
    Timer::WaitBounds,
    Timer::Tasks,
    Timer::Resources,
    Timer::Fleet,
    Timer::Brief,
    Timer::Account,
    Timer::Retention,
    Timer::Answers,
];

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

    fn child_deadline(&self, timer: Timer, now: Time, wall: Wall) -> Option<Time> {
        match timer {
            Timer::People => {
                let saved = match self.people.next_wall_expiry() {
                    Some(expiry) if self.people.ready() => Some(wall_time(now, wall, expiry)),
                    Some(_) | None => None,
                };
                earliest(earliest(self.people.next_deadline(), saved), self.watches.summary_deadline())
            }
            Timer::WaitBounds => self.waits.alarms().next(now, wall),
            Timer::Tasks => self.tasks.next_deadline(),
            Timer::Resources => crate::effects::resources::next_deadline(self),
            Timer::Fleet => self.fleet.next_deadline(),
            Timer::Brief => self.brief.next_deadline(),
            Timer::Account => self.accounts.next_deadline(),
            Timer::Retention => {
                if self.ready() && self.start_opened() && !self.settling() {
                    self.erasures.deadline()
                } else {
                    None
                }
            }
            Timer::Answers => {
                if !self.ready() {
                    return None;
                }
                let deadline = self.effect_deadline()?;
                Some(wall_time(now, wall, deadline))
            }
            Timer::Activate | Timer::Advance => unreachable!("not a child timer"),
        }
    }

    fn deadline(&self, now: Time, wall: Wall, new_work: bool) -> Option<Time> {
        let mut next = None;
        for timer in CHILD_TIMERS {
            if self.timer_runs(timer, new_work) {
                next = earliest(next, self.child_deadline(timer, now, wall));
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

    fn ordinary_due(&self, now: Time, wall: Wall, new_work: bool) -> Option<Timer> {
        for timer in CHILD_TIMERS {
            if self.timer_runs(timer, new_work)
                && let Some(deadline) = self.child_deadline(timer, now, wall)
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
    pub(crate) fn decision_header(&mut self, wrote: bool) -> Option<Record> {
        let marked = self.watches.take_ended_change();
        if wrote || marked || self.counters.dirty() { Some(self.counters.commit_record()) } else { None }
    }
}

fn wall_time(now: Time, wall: Wall, deadline: Wall) -> Time {
    now.saturating_add(Duration::from_nanos(deadline.as_nanos().saturating_sub(wall.as_nanos())))
}

fn earliest(left: Option<Time>, right: Option<Time>) -> Option<Time> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, None) => left,
        (None, right) => right,
    }
}
