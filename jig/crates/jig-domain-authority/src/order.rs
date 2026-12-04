//! Segment coverage and componentwise authority order (domain/authority.md, 4–5).

use alloc::boxed::Box;
pub use jig_domain_contract::effects::Lacks;
use jig_domain_contract::ops::AuthorityExecutor;

use skein_lib::{List, Queue};

use jig_domain_contract::settings::Budgets;

use crate::{Authority, Grant, Last, Limits, Name, Numbers, Pattern, left};

/// Resolve open-prefix symbolic grants after the root assigns a task number.
/// Each terminal gains that number in decimal, so its resulting pattern is a
/// subset of the prefix checked with the creator's batch. Returns `None` when
/// the result exceeds admission bounds; callers then refuse the whole batch.
#[must_use]
pub fn resolve_task_grants(symbolic: &[Grant], task: u64, limits: &Limits) -> Option<Box<[Grant]>> {
    if u32::try_from(symbolic.len()).ok()? > limits.grants {
        return None;
    }
    let mut decimal = [0_u8; 20];
    let mut at = decimal.len();
    let mut remaining = task;
    for _ in 0..decimal.len() {
        at = at.checked_sub(1)?;
        *decimal.get_mut(at)? = b'0'.checked_add(u8::try_from(remaining % 10).ok()?)?;
        remaining /= 10;
        if remaining == 0 {
            break;
        }
    }
    if remaining != 0 {
        return None;
    }
    let mut resolved = List::with_capacity(limits.grants);
    for grant in symbolic {
        let Last::Open(prefix) = &grant.pattern.last else { return None };
        let mut terminal = List::with_capacity(limits.segment_bytes);
        for byte in prefix {
            terminal.push(*byte).ok()?;
        }
        for byte in decimal.get(at..)? {
            terminal.push(*byte).ok()?;
        }
        let pattern = Pattern { segments: grant.pattern.segments.clone(), last: Last::Exact(terminal.into_boxed()) };
        if !crate::limits::pattern_within(&pattern, limits) {
            return None;
        }
        resolved.push(Grant { connector: grant.connector, kind: grant.kind, pattern }).ok()?;
    }
    Some(resolved.into_boxed())
}

/// One component deficit emitted by the pure `fits` query, without modifying either authority
/// value. (domain/authority.md, sections 4–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lack {
    /// Requested tool families do not fit.
    Tools,
    /// Requested resource grants do not fit.
    Grants,
    /// Requested executor kinds do not fit.
    Executors,
    /// Lifetime task capacity does not fit.
    Tasks,
    /// Descendant depth does not fit, including the creation level.
    Depth,
    /// Spend does not fit authority and current available funding.
    Spend,
    /// Ending deadline is too late.
    Deadline,
    /// Requested note scopes do not fit.
    Notes,
    /// Requested models do not fit: some is not among the creator's.
    Models,
}

pub use jig_domain_contract::settings::rules::{Implication, Implies};

/// Whether the pattern includes this name, compared segment by segment. Pure literal-segment
/// coverage query over caller-admitted `pattern` and `name`; exact/open terminals require an
/// additional segment; only open terminals include descendants. No allocation or child output.
#[must_use]
pub fn pattern_covers(pattern: &Pattern, name: &Name) -> bool {
    if name.segments.get(..pattern.segments.len()) != Some(pattern.segments.as_ref()) {
        return false;
    }
    match &pattern.last {
        Last::Exact(last) => {
            name.segments.len().checked_sub(1) == Some(pattern.segments.len())
                && name.segments.get(pattern.segments.len()) == Some(last)
        }
        Last::Open(last) => match name.segments.get(pattern.segments.len()) {
            Some(segment) => segment.starts_with(last),
            None => false,
        },
    }
}

/// Whether every name covered by `a` is covered by `b`, without enumerating names. Pure inclusion
/// query: every name covered by `a` must be covered by `b`; scans the caller- admitted owned
/// segments without allocation or child output.
#[must_use]
pub fn pattern_at_most(a: &Pattern, b: &Pattern) -> bool {
    match &b.last {
        Last::Exact(last) => match &a.last {
            Last::Exact(candidate) => a.segments == b.segments && candidate == last,
            Last::Open(_) => false,
        },
        Last::Open(last) => terminal_at_most(a, b, last),
    }
}

fn terminal_at_most(a: &Pattern, b: &Pattern, last: &[u8]) -> bool {
    if a.segments.get(..b.segments.len()) != Some(b.segments.as_ref()) {
        return false;
    }
    if let Some(segment) = a.segments.get(b.segments.len()) {
        return segment.starts_with(last);
    }
    match &a.last {
        Last::Exact(segment) | Last::Open(segment) => segment.starts_with(last),
    }
}

/// Every resource and kind of `a` must be included by this one grant `b`. Pure inclusion query of
/// `a` within one grant `b`, using the validated kind preorder; callers bound owned inputs. No
/// allocation or child output.
#[must_use]
pub fn grant_at_most(a: &Grant, b: &Grant, implies: &Implies) -> bool {
    a.connector == b.connector && implies.allows(a.connector, a.kind, b.kind) && pattern_at_most(&a.pattern, &b.pattern)
}

/// Whether a grant includes one named resource of the requested connector and kind. Pure query of
/// one `grant` covering the supplied connector, kind and literal `name`; callers bound the name and
/// grant. No allocation or child output.
#[must_use]
pub fn grant_covers(grant: &Grant, connector: u16, kind: u16, name: &Name, implies: &Implies) -> bool {
    grant.connector == connector && implies.allows(connector, kind, grant.kind) && pattern_covers(&grant.pattern, name)
}

/// Whether every part of `a` is at most `b`. Duplicate or reordered grants and executors need not
/// make equal values to make equivalent authority. Pure componentwise inclusion of `a` in `b`,
/// using admitted owned values and the validated kind preorder; compares permissions, not current
/// counters. No allocation or child output.
#[must_use]
pub fn at_most(a: &Authority, b: &Authority, implies: &Implies) -> bool {
    differences(a, b, b.delegation.tasks, b.delegation.depth, b.budget.spend, implies).is_empty()
}

/// Whether every part of `a` but its models is at most `b`. A policy's ceiling or a role naming
/// models beyond the rules' or the ceiling's is narrowed to their intersection (`Domain::models`,
/// section 6), not refused, so a policy's validity leaves models out.
pub(crate) fn at_most_but_models(a: &Authority, b: &Authority, implies: &Implies, budgets: Budgets) -> bool {
    let lacks = differences(
        a,
        b,
        b.delegation.tasks,
        b.delegation.depth,
        crate::numbers::spend_limit(budgets, b.budget.spend),
        implies,
    );
    Lacks { models: false, ..lacks }.is_empty()
}

/// Whether the child's authority fits, with spend and lifetime task capacity taken from separate
/// current inputs. A batch additionally consumes
/// one task slot for each immediate child and sums reservations. Pure fitting query over
/// caller-admitted child and creator values, current `numbers` and separate `tasks_left`; returns a
/// boolean and appends all deficits to the uncapped `lacks` queue without mutating inputs.
#[must_use]
pub fn fits(
    child: &Authority,
    creator: &Authority,
    numbers: &Numbers,
    tasks_left: u32,
    implies: &Implies,
    lacks: &mut Queue<Lack>,
) -> bool {
    let parts = fit_lacks(child, creator, numbers, tasks_left, implies, Budgets::On);
    if parts.tools {
        lacks.push(Lack::Tools);
    }
    if parts.grants {
        lacks.push(Lack::Grants);
    }
    if parts.executors {
        lacks.push(Lack::Executors);
    }
    if parts.tasks {
        lacks.push(Lack::Tasks);
    }
    if parts.depth {
        lacks.push(Lack::Depth);
    }
    if parts.spend {
        lacks.push(Lack::Spend);
    }
    if parts.deadline {
        lacks.push(Lack::Deadline);
    }
    if parts.notes {
        lacks.push(Lack::Notes);
    }
    if parts.models {
        lacks.push(Lack::Models);
    }
    parts.is_empty()
}

pub(crate) fn fit_lacks(
    child: &Authority,
    creator: &Authority,
    numbers: &Numbers,
    tasks_left: u32,
    implies: &Implies,
    budgets: Budgets,
) -> Lacks {
    let mut parts = differences(
        child,
        creator,
        tasks_left.min(creator.delegation.tasks),
        creator.delegation.depth.saturating_sub(1),
        crate::numbers::spend_limit(budgets, left(*numbers).min(creator.budget.spend)),
        implies,
    );
    if creator.delegation.depth == 0 {
        parts.depth = true;
    }
    if numbers.spent.checked_add(numbers.spent_below).is_none() {
        parts.spend = true;
    }
    parts
}

pub(crate) fn first_missing_executor(asked: &Authority, holder: &Authority) -> Option<AuthorityExecutor> {
    for kind in &asked.delegation.kinds {
        if !holder.delegation.kinds.contains(kind) {
            return Some(kind.contract());
        }
    }
    None
}

pub(crate) fn differences(
    a: &Authority,
    b: &Authority,
    tasks: u32,
    depth: u32,
    spend: u64,
    implies: &Implies,
) -> Lacks {
    let deadline_fits = match a.budget.deadline {
        Some(deadline) => match b.budget.deadline {
            Some(ceiling) => deadline <= ceiling,
            None => true,
        },
        None => b.budget.deadline.is_none(),
    };
    let mut lacks = Lacks {
        tools: a.tools.0 & !b.tools.0 != 0,
        grants: false,
        executors: first_missing_executor(a, b).is_some(),
        tasks: a.delegation.tasks > tasks,
        depth: a.delegation.depth > depth,
        spend: a.budget.spend > spend,
        deadline: !deadline_fits,
        notes: a.notes.0 & !b.notes.0 != 0,
        models: !a.models.at_most(b.models),
    };
    for grant in &a.grants {
        let mut covered = false;
        for ceiling in &b.grants {
            if grant_at_most(grant, ceiling, implies) {
                covered = true;
                break;
            }
        }
        if !covered {
            lacks.grants = true;
        }
    }
    for scope in &a.note_resources {
        let mut covered = false;
        for ceiling in &b.note_resources {
            if scope.connector == ceiling.connector && pattern_at_most(&scope.pattern, &ceiling.pattern) {
                covered = true;
                break;
            }
        }
        if !covered {
            lacks.notes = true;
        }
    }
    lacks
}
