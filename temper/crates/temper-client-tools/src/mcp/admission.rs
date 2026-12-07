//! Admission at the server's entrance (temper/docs/design/client/ctl/mcp.md, section 9).
use crate::limits::{MCP_ACTS, MCP_CALLS, MCP_STARTS, MCP_WAITS};
use skein_lib::{Duration, Id, Queue, Slab, Time};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Help,
    Read,
    Wait,
    Act,
}

/// The reservation held until a call answers or its cancellation settles.
pub type Place = Id<Class>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Calls,
    Waits,
    Acts,
    Starts,
}
impl Refused {
    #[must_use]
    pub const fn line(self) -> &'static [u8] {
        match self {
            Self::Calls => b"at most 4 calls run at once; call again when one has answered",
            Self::Waits => b"at most 2 waits run at once; call again when one has answered",
            Self::Acts => b"at most 2 acts run at once; call again when one has answered",
            Self::Starts => b"at most 4 calls start in a second; call again",
        }
    }
}

#[derive(Debug)]
pub struct Admission {
    active: Slab<Class>,
    starts: Queue<Time>,
}
impl Admission {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "the host constructs its admission state explicitly")]
    pub fn new() -> Self {
        Self { active: Slab::with_capacity(MCP_CALLS), starts: Queue::with_capacity(MCP_STARTS) }
    }

    /// Admit one call. `now` comes from the same monotonic clock on each call.
    /// A refusal consumes neither a place nor a start.
    pub fn admit(&mut self, now: Time, class: Class) -> Result<Place, Refused> {
        if self.active.is_full() {
            return Err(Refused::Calls);
        }
        let mut active = 0_u32;
        for (_, held) in &self.active {
            if *held == class {
                active = active.checked_add(1).expect("bounded active calls");
            }
        }
        match class {
            Class::Act if active >= MCP_ACTS => return Err(Refused::Acts),
            Class::Wait if active >= MCP_WAITS => return Err(Refused::Waits),
            Class::Help | Class::Read | Class::Wait | Class::Act => {}
        }
        for _ in 0..MCP_STARTS {
            let Some(first) = self.starts.iter().next() else { break };
            if now.saturating_since(*first) < Duration::from_secs(1) {
                break;
            }
            self.starts.pop().expect("a start elapsed");
        }
        if self.starts.room() == 0 {
            return Err(Refused::Starts);
        }
        let place = self.active.insert(class).expect("an admission place is free");
        self.starts.push(now);
        Ok(place)
    }

    /// Free a place, without forgetting when it started.
    pub fn release(&mut self, place: Place) {
        self.active.retire(place);
        self.active.reclaim();
    }
}
