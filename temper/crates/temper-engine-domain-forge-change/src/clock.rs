//! CI execution time (temper/docs/design/domain/forge/change/stalls.md, 2).
use crate::boundary::Commit;
use skein_lib::{Duration, Wall};

/// What a reading saw of pending CI at a head (stalls.md, 2.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Execution {
    Unknown,
    Waiting,
    Running,
}

/// One reading: execution, newest run and highest attempt read (0 for none).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Reading {
    pub execution: Execution,
    pub run: u64,
    pub attempt: u32,
}

/// The execution clock, counted through `at` under `since` and `head` (stalls.md, 2.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Clock {
    pub since: Wall,
    pub head: Commit,
    pub run: u64,
    pub attempt: u32,
    pub ran: Duration,
    pub waited: Duration,
    pub unknown: Duration,
    pub at: Wall,
    pub seen: Execution,
}

impl Clock {
    /// Count the interval since the last reading, less `outage`, to what it saw.
    /// Start afresh on a new wait, head, run or attempt (stalls.md, 2.2).
    #[must_use]
    pub fn observe(
        clock: Option<Clock>,
        since: Wall,
        head: Commit,
        reading: Reading,
        now: Wall,
        outage: Duration,
    ) -> Clock {
        let mut next = Clock {
            since,
            head,
            run: reading.run,
            attempt: reading.attempt,
            ran: Duration::ZERO,
            waited: Duration::ZERO,
            unknown: Duration::ZERO,
            at: now,
            seen: reading.execution,
        };
        if let Some(clock) = clock
            && clock.since == since
            && clock.head == head
        {
            next.run = clock.run.max(reading.run);
            next.attempt = clock.attempt.max(reading.attempt);
            if reading.run <= clock.run && reading.attempt <= clock.attempt {
                let counted = clock.counted(now, outage);
                next.ran = counted.ran;
                next.waited = counted.waited;
                next.unknown = counted.unknown;
            }
        }
        next
    }

    /// Project the last reading through `now`, excluding outage time in the open interval.
    #[must_use]
    pub fn counted(self, now: Wall, outage: Duration) -> Clock {
        let elapsed = now.as_nanos().saturating_sub(self.at.as_nanos()).saturating_sub(outage.as_nanos());
        let elapsed = Duration::from_nanos(elapsed);
        let mut counted = Clock { at: now, ..self };
        match self.seen {
            Execution::Running => counted.ran = self.ran.saturating_add(elapsed),
            Execution::Waiting => counted.waited = self.waited.saturating_add(elapsed),
            Execution::Unknown => counted.unknown = self.unknown.saturating_add(elapsed),
        }
        counted
    }

    /// Running time at `now`, including only the open interval if it was running.
    #[must_use]
    pub fn ran(&self, now: Wall) -> Duration {
        self.counted(now, Duration::ZERO).ran
    }

    /// Waiting time at `now`, including only the open interval if it was waiting.
    #[must_use]
    pub fn waited(&self, now: Wall) -> Duration {
        self.counted(now, Duration::ZERO).waited
    }

    /// Unknown time at `now`, including only the open interval if it was unknown.
    #[must_use]
    pub fn unknown(&self, now: Wall) -> Duration {
        self.counted(now, Duration::ZERO).unknown
    }

    /// Time to the execution or runner bound if the last reading continues (stalls.md, 2.3).
    #[must_use]
    pub fn remaining(&self, now: Wall, limits: &crate::Limits) -> Duration {
        let clock = self.counted(now, Duration::ZERO);
        let unknown = clock.unknown.as_nanos();
        let grace = limits.unknown_grace.as_nanos();
        let counted = clock.ran.as_nanos().saturating_add(unknown.saturating_sub(grace));
        let waited = clock.waited.as_nanos();
        let stall = limits.stall.as_nanos();
        let runner = limits.runner_wait.as_nanos();
        if counted >= stall || waited >= runner {
            return Duration::ZERO;
        }
        let remaining = match self.seen {
            Execution::Running => stall.saturating_sub(counted),
            Execution::Unknown => grace.saturating_sub(unknown).saturating_add(stall.saturating_sub(counted)),
            Execution::Waiting => runner.saturating_sub(waited),
        };
        Duration::from_nanos(remaining)
    }
}
