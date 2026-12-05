//! Scalar host-unit ceilings and exact accounting (smith/docs/design/domain/budget.md and smith/docs/design/domain/run.md, section 9
//! ). Sessions price usage; the run never reprices it.

use crate::charter::{Llm, Reserve};
use alloc::boxed::Box;

use skein_lib::Duration;

/// A part of a run's budget supplied by its host (smith/docs/design/domain/budget.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    /// Its completions.
    Turns,
    /// Its spend in the host's unit.
    Spend,
    /// Its monotonic wall time.
    Time,
}

/// The most of a part the agent admits, returned with an entrance refusal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ceiling {
    /// The most completions.
    Turns(u32),
    /// The most spend in the host's unit.
    Spend(u64),
    /// The most monotonic wall time.
    Time(Duration),
}

/// Why the agent refuses a budget before effects (smith/docs/design/domain/run.md, section 4 and smith/docs/design/domain/budget.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BudgetRefusal {
    /// A part asks for more than the agent admits.
    Ceiling(Ceiling),
    /// A part asks for nothing.
    Empty(Part),
    /// The budget cannot hold its finishing reserve.
    Reserve(Part),
    /// A change contract needs more check time than its finishing reserve holds.
    Checks { reserve: Duration, checks: Duration },
    /// The spend cannot pay for one of main's most costly completions.
    Completion { most: u64 },
}

/// A model rate that the host must price above zero (smith/docs/design/domain/budget.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rate {
    /// New input.
    Input,
    /// Input read from the cache.
    Cached,
    /// Input written to the cache when priced apart.
    CacheWrite,
    /// Output, including reasoning.
    Output,
}

/// Host-supplied activation budget shared by every conversation. At admission,
/// zero turns or time takes the agent's ceiling; zero spend is refused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Budget {
    /// Maximum completions; spend for each is reserved before provider work.
    pub turns: u32,

    /// Host-unit ceiling shared by spent charges and live reservations.
    pub spend: u64,

    /// Monotonic activation time; expiry immediately settles cancellation.
    pub time: Duration,
}

/// The share a `sub_agent` call asks for: each part optional, spend never asked.
/// Contract: smith/docs/design/domain/run.md, section 5.3.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Share {
    pub turns: Option<u32>,

    pub time: Option<Duration>,
}

impl Share {
    /// Neither part asked for: the child receives the ordinary pool.
    pub const UNASKED: Self = Self { turns: None, time: None };
}

/// A child's effective share and how each part was set (smith/docs/design/domain/run.md, section 5.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Granted {
    pub turns: u32,

    pub time: Duration,

    /// All spend left above the finishing reserve when asked, never shown to the model.
    pub spend: u64,

    pub turns_set: Set,

    pub time_set: Set,
}

/// How the run set one part of a child's share.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Set {
    /// As asked, within what was left above the reserve.
    Asked,

    /// Not asked: all of what was left above the reserve.
    Pool,

    /// Asked for more than was left above the reserve, and lowered to it.
    Reserve,

    /// Lowered to the asker's call deadline; time only.
    Deadline,
}

/// The run's budget stage, recorded for its watchers (smith/docs/design/domain/budget.md, section 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stage {
    /// Work draws on the ordinary pool.
    Ordinary,

    /// The ordinary pool is spent and main finishes on the reserve.
    WindDown,
}

/// Host-supplied rates: Session charges reported usage; Run derives completion
/// maxima from them (smith/docs/design/domain/budget.md). Absent cache-write pricing uses
/// the input rate. The run refuses zero rates or a zero unit before discovery;
/// Session keeps its own generic charging policy.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Prices {
    /// Fresh input rate.
    pub input: u64,

    /// Cache-read rate.
    pub cached: u64,

    /// Separate cache-write rate; absent writes use `input`.
    pub cache_write: Option<u64>,

    /// Output rate.
    pub output: u64,

    /// Positive rate denominator.
    pub unit: u32,
}

/// Charged activation accounting with each supplied raw count, absent until
/// any completion reports it. A failed addition leaves every field unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Spend {
    /// Completion count.
    pub turns: u32,

    /// Fresh input tokens.
    pub input: Option<u64>,

    /// Output tokens.
    pub output: Option<u64>,

    /// Cache-read tokens.
    pub cache_read: Option<u64>,

    /// Cache-write tokens.
    pub cache_write: Option<u64>,

    /// Reported reasoning tokens, already within output and never charged again.
    pub reasoning: Option<u64>,

    /// Own completion units summed once across all conversations.
    pub units: u64,
}

/// Scalar or time ceiling that prevents a subsequent completion.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Exhausted {
    /// Completion ceiling reached.
    Turns,

    /// Host-unit ceiling reached.
    Spend,

    /// Monotonic deadline reached.
    Time,
    /// A session exceeded its receiving token ceiling for one kind.
    Tokens(ReceivingLimit),
    /// Checked priced or raw usage arithmetic could not represent the total.
    Overflow(Overflow),
}

/// Which checked budget arithmetic overflowed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Overflow {
    /// Priced spend could not be represented.
    Spend,
    /// Raw completion usage could not be represented.
    Usage,
}

/// Session receiving token cap, distinct from the run's scalar ceiling.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReceivingLimit {
    /// Fresh input cap.
    Input,

    /// Output cap.
    Output,

    /// Cache-read cap.
    CacheRead,

    /// Cache-write cap.
    CacheWrite,
}

impl Spend {
    /// Empty activation accounting.
    pub const ZERO: Spend =
        Spend { turns: 0, input: None, output: None, cache_read: None, cache_write: None, reasoning: None, units: 0 };

    /// Add only a fully representable increment. No part of a failed addition
    /// is charged.
    #[must_use]
    pub fn accumulate(self, increment: Spend) -> Option<Spend> {
        Some(Spend {
            turns: self.turns.checked_add(increment.turns)?,
            input: add_count(self.input, increment.input).ok()?,
            output: add_count(self.output, increment.output).ok()?,
            cache_read: add_count(self.cache_read, increment.cache_read).ok()?,
            cache_write: add_count(self.cache_write, increment.cache_write).ok()?,
            reasoning: add_count(self.reasoning, increment.reasoning).ok()?,
            units: self.units.checked_add(increment.units)?,
        })
    }

    /// Exact terminal raw residual. Units are delivered separately by Priced.
    #[must_use]
    pub fn unreported(self, reported: Spend) -> Spend {
        Spend {
            turns: self.turns.checked_sub(reported.turns).expect("reported completions belong to session"),
            input: residual_count(self.input, reported.input),
            output: residual_count(self.output, reported.output),
            cache_read: residual_count(self.cache_read, reported.cache_read),
            cache_write: residual_count(self.cache_write, reported.cache_write),
            reasoning: residual_count(self.reasoning, reported.reasoning),
            ..Spend::ZERO
        }
    }
}

fn add_count(previous: Option<u64>, received: Option<u64>) -> Result<Option<u64>, Overflow> {
    match previous {
        Some(previous) => match received {
            Some(received) => Ok(Some(previous.checked_add(received).ok_or(Overflow::Usage)?)),
            None => Ok(Some(previous)),
        },
        None => Ok(received),
    }
}

fn residual_count(total: Option<u64>, reported: Option<u64>) -> Option<u64> {
    match total {
        Some(total) => match reported {
            Some(reported) => Some(total.checked_sub(reported).expect("reported usage belongs to session")),
            None => Some(total),
        },
        None => {
            assert!(reported.is_none(), "reported count belongs to the session total");
            None
        }
    }
}

impl Prices {
    /// The highest input, cached and cache-write rate, reserved before provider work.
    #[must_use]
    pub const fn reserved_input(self) -> u64 {
        let highest = if self.cached > self.input { self.cached } else { self.input };
        match self.cache_write {
            Some(write) => {
                if write > highest {
                    write
                } else {
                    highest
                }
            }
            None => highest,
        }
    }

    /// Refuse the first unpriced rate at the run's entrance; sessions remain generic.
    pub const fn check(self) -> Result<(), Rate> {
        if self.input == 0 {
            return Err(Rate::Input);
        }
        if self.cached == 0 {
            return Err(Rate::Cached);
        }
        if let Some(0) = self.cache_write {
            return Err(Rate::CacheWrite);
        }
        if self.output == 0 {
            return Err(Rate::Output);
        }
        Ok(())
    }
}

impl Budget {
    /// Check scalar parts against the agent's ceilings before any effects.
    pub fn check(&self, limit: &Budget) -> Result<(), BudgetRefusal> {
        if self.spend == 0 {
            return Err(BudgetRefusal::Empty(Part::Spend));
        }
        if self.turns > limit.turns {
            return Err(BudgetRefusal::Ceiling(Ceiling::Turns(limit.turns)));
        }
        if self.spend > limit.spend {
            return Err(BudgetRefusal::Ceiling(Ceiling::Spend(limit.spend)));
        }
        if self.time > limit.time {
            return Err(BudgetRefusal::Ceiling(Ceiling::Time(limit.time)));
        }
        Ok(())
    }

    /// Resolve absent turn and time bounds to the agent's ceilings. Spend is unchanged.
    #[must_use]
    pub fn with_ceiling_defaults(self, ceilings: &Budget) -> Budget {
        Budget {
            turns: if self.turns == 0 { ceilings.turns } else { self.turns },
            time: if self.time == Duration::ZERO { ceilings.time } else { self.time },
            spend: self.spend,
        }
    }

    pub(crate) fn is_workable(&self) -> bool {
        self.turns > 0 && self.spend > 0 && self.time > Duration::ZERO
    }

    pub(crate) fn exhausted(&self, spent: Spend) -> Option<Exhausted> {
        if spent.turns >= self.turns {
            Some(Exhausted::Turns)
        } else if spent.units >= self.spend {
            Some(Exhausted::Spend)
        } else {
            None
        }
    }

    pub(crate) fn remainder(&self, spent: Spend, time: Duration) -> Budget {
        Budget { turns: self.turns.saturating_sub(spent.turns), spend: self.spend.saturating_sub(spent.units), time }
    }
}

/// Whether a run may start, shared by the entrance, local host and `smith check`.
/// A change contract supplies its configured check deadline; other contracts
/// supply none (smith/docs/design/domain/run.md, section 4, and smith/docs/design/domain/budget.md, section 1).
pub fn admit(
    budget: &Budget,
    reserve: Reserve,
    main: &Llm,
    ceilings: &Budget,
    checks: Option<Duration>,
) -> Result<(), BudgetRefusal> {
    budget.check(ceilings)?;
    let budget = budget.with_ceiling_defaults(ceilings);
    if reserve.turns >= budget.turns {
        return Err(BudgetRefusal::Reserve(Part::Turns));
    }
    if reserve.time >= budget.time {
        return Err(BudgetRefusal::Reserve(Part::Time));
    }
    let most = most_costly(main).ok_or(BudgetRefusal::Reserve(Part::Spend))?;
    if most > budget.spend {
        return Err(BudgetRefusal::Completion { most });
    }
    let reserved = reserve_spend(reserve, main).ok_or(BudgetRefusal::Reserve(Part::Spend))?;
    if reserved >= budget.spend {
        return Err(BudgetRefusal::Reserve(Part::Spend));
    }
    if let Some(checks) = checks
        && reserve.time < checks
    {
        return Err(BudgetRefusal::Checks { reserve: reserve.time, checks });
    }
    Ok(())
}

/// Main's full input window at the highest input rate and output at its rate,
/// using its selected speed's prices when set and rounding up once.
/// Contract: smith/docs/design/domain/budget.md.
#[must_use]
pub fn most_costly(main: &Llm) -> Option<u64> {
    let prices = match &main.speed {
        Some(speed) => speed.prices,
        None => main.prices,
    };
    let input = u128::from(main.window).checked_mul(u128::from(prices.reserved_input()))?;
    let output = u128::from(main.output).checked_mul(u128::from(prices.output))?;
    let sum = input.checked_add(output)?;
    let unit = u128::from(prices.unit);
    let rounded = sum.checked_div(unit)?.checked_add(u128::from(sum.checked_rem(unit)? != 0))?;
    u64::try_from(rounded).ok()
}

/// Main's finishing turns, each charged at its maximum completion cost.
#[must_use]
pub fn reserve_spend(reserve: Reserve, main: &Llm) -> Option<u64> {
    most_costly(main)?.checked_mul(u64::from(reserve.turns))
}

/// Remaining ordinary credit, above main's finishing reserve in each part.
pub(crate) fn ordinary(budget: &Budget, reserve: Reserve, reserve_spend: u64, spent: Spend, left: Duration) -> Budget {
    let remaining = budget.remainder(spent, left);
    Budget {
        turns: remaining.turns.saturating_sub(reserve.turns),
        spend: remaining.spend.saturating_sub(reserve_spend),
        time: Duration::from_nanos(remaining.time.as_nanos().saturating_sub(reserve.time.as_nanos())),
    }
}

/// Ordinary credit from the usage-line snapshot's whole milliseconds, saturating at zero.
pub(crate) fn left(standing: &crate::facts::Standing) -> Budget {
    Budget {
        turns: standing.turns_limit.saturating_sub(standing.turns).saturating_sub(standing.reserve.turns),
        spend: standing.spend_limit.saturating_sub(standing.spend).saturating_sub(standing.reserve_spend),
        time: Duration::from_millis(
            (standing.time_limit.as_millis())
                .saturating_sub(standing.time.as_millis())
                .saturating_sub(standing.reserve.time.as_millis()),
        ),
    }
}

/// Root admission decision before any Client effect. Closing has its
/// existing terminal right and must never be reported as scalar exhaustion.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CompletionPermit {
    /// Live conversation with remaining global allowance.
    Allowed,

    /// The main awaits durable acknowledgement credit before its unsent completion.
    Held,

    /// Main's final completion, with its note once before any provider reservation.
    Final { note: Option<Box<[u8]>> },

    /// Live conversation prevented by a scalar ceiling.
    Denied(
        /// Exact scalar dimension.
        Exhausted,
    ),

    /// Stale or closing conversation; settle its unsent completion as Closed.
    Closing,
}
