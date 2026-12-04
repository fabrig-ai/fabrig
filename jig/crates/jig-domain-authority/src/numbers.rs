//! Carved funding and exact spend (domain/authority-budgets.md, section 1).
//!
//! These functions own no counters: the tasks child keeps its own numbers,
//! and the root translates their values. An arithmetic or accounting
//! refusal returns `None` without changing any caller's state. Batch slices
//! have already been admitted under the caller's task limit. The caller
//! checks funder links and commits a task's settlement once; these
//! snapshots cannot recognize a duplicate settlement.

use jig_domain_contract::settings::Budgets;

use crate::{Authority, Rules};

/// The four numbers against one current allotment, including spend recorded past its budget.
/// Caller-owned allotment snapshot; value queries return replacements without keeping a ledger or
/// recognizing duplicate settlements. (domain/authority-budgets.md, section 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Numbers {
    /// Full amount reserved for this current allotment.
    pub budget: u64,
    /// Spend charged directly to this allotment.
    pub spent: u64,
    /// Settled spend from allotments funded below it, counted once by the caller.
    pub spent_below: u64,
    /// Full budgets of directly funded allotments still open.
    pub reserved: u64,
}

/// What is available, never below zero. Pure snapshot query: subtract direct spend, settled
/// descendant spend and reservations, flooring available funding at zero without emitting output.
#[must_use]
pub fn left(numbers: Numbers) -> u64 {
    numbers.budget.saturating_sub(numbers.spent).saturating_sub(numbers.spent_below).saturating_sub(numbers.reserved)
}

/// The spend dimension of a ceiling, when checking whether to admit work.
pub(crate) const fn spend_limit(budgets: Budgets, limit: u64) -> u64 {
    match budgets {
        Budgets::On => limit,
        Budgets::Off => u64::MAX,
    }
}

/// A run holds back at most half of what its task has left, where half funds a run.
/// Where the authority may start a delegate and half, rounded down, is above the deployment's
/// minimum, take half; otherwise take what is left. Either share is capped by the deployment.
/// With budgets off, take that cap regardless of the task's balance
/// (jig/docs/design/domain/authority-budgets.md, section 1).
#[must_use]
pub fn run_spend(rules: &Rules, budgets: Budgets, authority: &Authority, numbers: Numbers) -> u64 {
    if budgets == Budgets::Off {
        return rules.maximum_run_spend;
    }
    let delegation = &authority.delegation;
    let available = left(numbers);
    let half = available.saturating_div(2);
    let share = if !delegation.kinds.is_empty()
        && delegation.tasks > 0
        && delegation.depth > 0
        && half > rules.minimum_run_spend
    {
        half
    } else {
        available
    };
    share.min(rules.maximum_run_spend)
}

/// Reserve every budget in one checked batch, or refuse all of it. Pure checked batch reservation
/// over caller-admitted `budgets`; returns replacement funder numbers or `None` on
/// arithmetic/accounting refusal, with no partial mutation.
#[must_use]
pub fn carve(funder: Numbers, amounts: &[u64], budgets: Budgets) -> Option<Numbers> {
    valid(funder)?;
    let mut requested = 0_u64;
    for budget in amounts {
        requested = requested.checked_add(*budget)?;
    }
    if budgets == Budgets::On && requested > left(funder) {
        return None;
    }
    let result = Numbers { reserved: funder.reserved.checked_add(requested)?, ..funder };
    valid(result)?;
    Some(result)
}

/// Close an allotment: remove its full reservation and count all its spend below its funder. Every
/// allotment it funded must have settled first. The caller verifies its recorded reservation;
/// aggregate numbers alone cannot identify a task or prevent duplicate settlement. Pure checked
/// settlement returning replacement funder numbers or `None`; `ended` must have no open
/// reservations and the caller must commit the end exactly once.
#[must_use]
pub fn settle(funder: Numbers, ended: Numbers) -> Option<Numbers> {
    valid(funder)?;
    valid(ended)?;
    if ended.reserved != 0 {
        return None;
    }
    let reserved = funder.reserved.checked_sub(ended.budget)?;
    let spent_below = funder.spent_below.checked_add(spend(ended)?)?;
    let result = Numbers { spent_below, reserved, ..funder };
    valid(result)?;
    Some(result)
}

/// Charge a checked amount, admitting at most what is left while budgets are on. The caller
/// commits this replacement with the accepted effect or completion.
#[must_use]
pub fn charge(task: Numbers, amount: u64, budgets: Budgets) -> Option<Numbers> {
    valid(task)?;
    if budgets == Budgets::On && amount > left(task) {
        return None;
    }
    let numbers = Numbers { spent: task.spent.checked_add(amount)?, ..task };
    valid(numbers)?;
    Some(numbers)
}

fn spend(numbers: Numbers) -> Option<u64> {
    numbers.spent.checked_add(numbers.spent_below)
}

fn valid(numbers: Numbers) -> Option<()> {
    spend(numbers)?.checked_add(numbers.reserved)?;
    Some(())
}
