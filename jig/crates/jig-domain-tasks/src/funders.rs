//! Authentic finite periods/pools and task-allotment accounting
//! (domain/tasks/README.md, section 2; domain/authority-budgets.md, section 1).
//! Root authorizes new allocations; tasks reserves, charges and closes their
//! financial links once, emitting rows for one root decision. No move
//! and retires superseded sources after their last reservations settle.
pub(crate) mod refunding;
use jig_domain_contract::settings::Budgets;

use crate::domain::{Domain, publish, record, refused, task_mut};
use crate::{Funder, Limits, Numbers, Refusal, Request, Stored};
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn total(numbers: Numbers) -> Option<u64> {
    numbers.spent.checked_add(numbers.spent_below)
}

pub(crate) fn remaining(numbers: Numbers) -> Option<u64> {
    Some(numbers.budget.saturating_sub(total(numbers)?))
}

fn used(numbers: Numbers) -> Option<u64> {
    total(numbers)?.checked_add(numbers.reserved)
}

pub(crate) fn available(numbers: Numbers) -> Option<u64> {
    let used = used(numbers)?;
    Some(numbers.budget.saturating_sub(used))
}

/// Admission checks the budget independently of the arithmetic that maintains the ledger.
pub(crate) fn fits(domain: &Domain, numbers: Numbers) -> bool {
    let Some(used) = used(numbers) else { return false };
    domain.budgets == Budgets::Off || used <= numbers.budget
}

/// Check a new reservation or charge (not the outstanding balance from earlier decisions).
pub(crate) fn can_add(domain: &Domain, numbers: Numbers, amount: u64) -> bool {
    let Some(used) = used(numbers) else { return false };
    used.checked_add(amount).is_some()
        && (domain.budgets == Budgets::Off || amount <= numbers.budget.saturating_sub(used))
}

/// Debit a root-authorized effect at its described maximum, exactly once in
/// the decision that creates its outbox entry (domain/authority-budgets.md, 1).
pub(crate) fn charge_effect(
    domain: &mut Domain,
    env: &Env<Limits>,
    funder: Funder,
    maximum: u64,
    out: &mut Queue<Request>,
) {
    if maximum == 0 {
        return;
    }
    match funder {
        Funder::Task(number) => {
            let row = record(domain, number).expect("checked effect task");
            assert!(
                can_add(domain, row.numbers, maximum) && representable(domain, number, maximum),
                "root admitted the effect price"
            );
            let row = &mut task_mut(domain, number).expect("priced effect task").record;
            row.numbers.spent = row.numbers.spent.checked_add(maximum).expect("checked effect price");
            publish(domain, env, number, out);
        }
        Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => {
            let numbers = domain.funding.get(&funder).expect("effect source opened in this decision").numbers;
            assert!(can_add(domain, numbers, maximum), "root admitted the holder's effect price");
            let ledger = domain.funding.get_mut(&funder).expect("effect source opened in this decision");
            ledger.numbers.spent = ledger.numbers.spent.checked_add(maximum).expect("effect maximum fits source");
            save_funding(domain, funder, out);
        }
    }
}

/// Task sources cannot end while any incoming allocation remains live.
pub(crate) fn funded_live(domain: &Domain, funder: u64) -> bool {
    for (number, _) in &domain.names {
        if *number != funder && record(domain, *number).expect("live name").funder == Funder::Task(funder) {
            return true;
        }
    }
    false
}

pub(crate) fn source_live(domain: &Domain, funder: Funder) -> bool {
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("live name");
        if task.funder == funder && task.recurring().is_some() {
            return true;
        }
    }
    false
}

pub(crate) fn can_reserve(
    domain: &Domain,
    creator: crate::Party,
    batch: &[crate::New],
    result_proposal: Option<u64>,
    direct_finish: Option<(u64, u64)>,
    pool: Option<(Funder, Numbers)>,
) -> bool {
    for new in batch {
        let budget = if new.recurring.is_some() { 0 } else { new.authority.budget.spend };
        if new.numbers != (Numbers { budget, spent: 0, spent_below: 0, reserved: 0 }) {
            return false;
        }
        match new.funder {
            Funder::Task(number) => {
                let Some(funder) = record(domain, number) else {
                    return false;
                };
                let ancestor = match creator {
                    crate::Party::Task(requester) => below(domain, requester, number, domain.names.len()),
                    crate::Party::Person(_) | crate::Party::Deployment { .. } => false,
                };
                let proposal_matches = match &funder.proposal {
                    Some(proposal) => Some(proposal.number) == result_proposal,
                    None => false,
                };
                let finishing_result = result_proposal.is_some()
                    && number
                        == match creator {
                            crate::Party::Task(task) => task,
                            crate::Party::Person(_) | crate::Party::Deployment { .. } => 0,
                        }
                    && funder.result_proposal()
                    && proposal_matches;
                if !ancestor || funder.project != new.project || !(mutable(&funder.phase) || finishing_result) {
                    return false;
                }
                let mut after = funder.numbers;
                if let Some((finishing, charge)) = direct_finish
                    && finishing == number
                {
                    let Some(reserved) = after.reserved.checked_sub(funder.run_reserved()) else { return false };
                    let Some(spent) = after.spent.checked_add(charge) else { return false };
                    after.reserved = reserved;
                    after.spent = spent;
                }
                for sibling in batch {
                    if sibling.funder == new.funder {
                        let Some(reserved) = after.reserved.checked_add(sibling.numbers.budget) else {
                            return false;
                        };
                        after.reserved = reserved;
                    }
                }
                if !fits(domain, after) {
                    return false;
                }
            }
            Funder::Pool { project, .. } | Funder::Period { project, .. } | Funder::Recurring { project, .. } => {
                match new.funder {
                    Funder::Recurring { task, .. } if creator != crate::Party::Task(task) => return false,
                    Funder::Recurring { .. } | Funder::Task(_) | Funder::Pool { .. } | Funder::Period { .. } => {}
                }
                if project != new.project {
                    return false;
                }
                let mut after = match domain.funding.get(&new.funder) {
                    Some(ledger) => ledger.numbers,
                    None => match pool {
                        Some((funder, numbers)) if funder == new.funder => numbers,
                        Some(_) | None => return false,
                    },
                };
                for sibling in batch {
                    if sibling.funder == new.funder {
                        let Some(reserved) = after.reserved.checked_add(sibling.numbers.budget) else {
                            return false;
                        };
                        after.reserved = reserved;
                    }
                }
                if !fits(domain, after) {
                    return false;
                }
            }
        }
    }
    true
}

pub(crate) fn reserve(domain: &mut Domain, env: &Env<Limits>, batch: &[crate::New], out: &mut Queue<Request>) {
    for new in batch {
        match new.funder {
            Funder::Task(number) => {
                let task = task_mut(domain, number).expect("funder admitted");
                task.record.numbers.reserved =
                    task.record.numbers.reserved.checked_add(new.numbers.budget).expect("reservation admitted");
                publish(domain, env, number, out);
            }
            // Ordinary external reservations are owned here, in the Make commit.
            Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => {
                let ledger = domain.funding.get_mut(&new.funder).expect("finite source admitted");
                ledger.numbers.reserved =
                    ledger.numbers.reserved.checked_add(new.numbers.budget).expect("reservation admitted");
                save_funding(domain, new.funder, out);
            }
        }
    }
}

/// Replace one live allotment and its authentic reservation in one child decision.
/// The caller checks policy authority; this preflights both finite balances.
pub(crate) fn can_resize(domain: &Domain, number: u64, budget: u64) -> bool {
    let Some(task) = record(domain, number) else { return false };
    let mut next = task.numbers;
    next.budget = budget;
    if !fits(domain, next) {
        return false;
    }
    let source = match task.funder {
        Funder::Task(parent) => match record(domain, parent) {
            Some(parent) => parent.numbers,
            None => return false,
        },
        Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => {
            match domain.funding.get(&task.funder) {
                Some(ledger) => ledger.numbers,
                None => return false,
            }
        }
    };
    let mut next_source = source;
    let Some(released) = source.reserved.checked_sub(task.numbers.budget) else { return false };
    let Some(reserved) = released.checked_add(budget) else {
        return false;
    };
    next_source.reserved = reserved;
    fits(domain, next_source)
}

pub(crate) fn resize(domain: &mut Domain, env: &Env<Limits>, number: u64, budget: u64, out: &mut Queue<Request>) {
    assert!(can_resize(domain, number, budget), "allotment preflighted");
    let task = record(domain, number).expect("live allotment");
    let source = task.funder;
    let old = task.numbers.budget;
    match source {
        Funder::Task(parent) => {
            let reserved = record(domain, parent).expect("live task source").numbers.reserved;
            let replaced = reserved
                .checked_sub(old)
                .expect("reservation preflighted")
                .checked_add(budget)
                .expect("reservation preflighted");
            task_mut(domain, parent).expect("live task source").record.numbers.reserved = replaced;
            publish(domain, env, parent, out);
        }
        Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => {
            let ledger = domain.funding.get_mut(&source).expect("finite source");
            ledger.numbers.reserved = ledger
                .numbers
                .reserved
                .checked_sub(old)
                .expect("reservation preflighted")
                .checked_add(budget)
                .expect("reservation preflighted");
            save_funding(domain, source, out);
        }
    }
    task_mut(domain, number).expect("live allotment").record.numbers.budget = budget;
}

pub(crate) fn end(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let task = record(domain, number).expect("ending task live");
    let funder = task.funder;
    let budget = task.numbers.budget;
    let spent = total(task.numbers).expect("total checked on charge and restore");
    match funder {
        Funder::Task(parent) => {
            let parent_number = parent;
            let parent = task_mut(domain, parent_number).expect("funder remains live until its allocations close");
            parent.record.numbers.reserved =
                parent.record.numbers.reserved.checked_sub(budget).expect("allotment reserved on admission");
            parent.record.numbers.spent_below = parent
                .record
                .numbers
                .spent_below
                .checked_add(spent)
                .expect("root ensures priced aggregates fit accounting unit");
            crate::closer::take_available(domain, env, parent_number, out);
            publish(domain, env, parent_number, out);
        }
        Funder::Pool { project, .. } | Funder::Period { project, .. } | Funder::Recurring { project, .. } => {
            if let Some(ledger) = domain.funding.get_mut(&funder) {
                ledger.numbers.reserved = ledger.numbers.reserved.checked_sub(budget).expect("allotment reserved");
                ledger.numbers.spent_below =
                    ledger.numbers.spent_below.checked_add(spent).expect("priced aggregate fits unit");
                save_funding(domain, funder, out);
            } else {
                // Zero-budget tasks can outlive their ledger; only a live period receives their spend.
                assert_eq!(budget, 0, "only zero-budget tasks outlive their ledger");
                if spent > 0
                    && let Some(period) = newest_period(domain, project)
                {
                    let current = Funder::Period { project, period };
                    let ledger = domain.funding.get_mut(&current).expect("newest live period");
                    ledger.numbers.spent_below =
                        ledger.numbers.spent_below.checked_add(spent).expect("priced aggregate fits unit");
                    save_funding(domain, current, out);
                }
            }
            retire(domain, out);
        }
    }
}

pub(crate) fn link(domain: &Domain) -> Result<(), crate::RestoreFailure> {
    for (funder, ledger) in &domain.funding {
        if let Some(parent) = ledger.parent
            && !domain.funding.contains_key(&parent)
        {
            return Err(crate::RestoreFailure {
                key: crate::Key::Ledger(*funder),
                cause: crate::RestoreCause::Link { target: crate::Key::Ledger(parent) },
            });
        }
    }
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("live name");
        let funder = task.funder;
        let found = match funder {
            Funder::Task(target) => record(domain, target).is_some(),
            Funder::Pool { project, period, .. }
            | Funder::Period { project, period }
            | Funder::Recurring { project, period, .. } => {
                domain.funding.contains_key(&funder)
                    || (task.numbers.budget == 0 && newer_period(domain, project, period))
            }
        };
        if !found {
            let target = match funder {
                Funder::Task(target) => crate::Key::Live(target),
                Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => crate::Key::Ledger(funder),
            };
            return Err(crate::RestoreFailure {
                key: crate::Key::Live(*number),
                cause: crate::RestoreCause::Link { target },
            });
        }
    }
    Ok(())
}

/// Each eventual period posting must fit its integer representation, independently of conservation.
pub(crate) fn restore_fits(domain: &Domain) -> Result<(), crate::RestoreFailure> {
    for (funder, ledger) in &domain.funding {
        let destination =
            crate::RestoreFailure { key: crate::Key::Ledger(*funder), cause: crate::RestoreCause::Accounting };
        let mut eventual = total(ledger.numbers).ok_or(destination.clone())?;
        for (_, pool) in &domain.funding {
            if pool.parent == Some(*funder) {
                let spent = total(pool.numbers).ok_or(crate::RestoreFailure {
                    key: crate::Key::Ledger(pool.funder),
                    cause: crate::RestoreCause::Accounting,
                })?;
                let sum = eventual.checked_add(spent).ok_or(destination.clone())?;
                eventual = sum;
            }
        }
        for (number, _) in &domain.names {
            if match posting_period(domain, *number) {
                Some(period) => period.funder() == *funder,
                None => false,
            } {
                let spent =
                    total(record(domain, *number).expect("live name").numbers).ok_or(crate::RestoreFailure {
                        key: crate::Key::Live(*number),
                        cause: crate::RestoreCause::Accounting,
                    })?;
                let sum = eventual.checked_add(spent).ok_or(destination.clone())?;
                eventual = sum;
            }
        }
    }
    Ok(())
}

/// Owned finite external period or person-pool accounting; tasks mutates the authentic counters and
/// emits ledger saves for the root's atomic commit. (domain/tasks/README.md, sections 2–3).
/// (domain/authority-budgets.md, section 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FundingRecord {
    /// Actual opening wall and supplied next boundary, only for project periods.
    pub period: Option<crate::PeriodTimes>,
    /// Durable period/pool identity; task sources use live `TaskRecord` counters instead of a
    /// separate ledger.
    pub funder: Funder,
    /// Pool's original project period; a period has `None`, and no current event changes this
    /// link.
    pub parent: Option<Funder>,
    /// Authentic finite accounting owned by tasks; external ledgers have zero direct spent and
    /// receive settled expense in `spent_below`. Root borrows these values for policy checks.
    pub numbers: Numbers,
    /// Lifetime task allotment used by a standing root's archived period; zero for other ledgers.
    pub made: u32,
    /// A superseded source is closed after its last reservation settles; its saved row retains
    /// the period's history and cannot fund new work.
    pub closed: bool,
}

pub(crate) fn save_funding(domain: &Domain, funder: Funder, out: &mut Queue<Request>) {
    let ledger = *domain.funding.get(&funder).expect("funding admitted");
    out.push(Request::Save { record: Stored::Ledger(ledger) });
}

pub(crate) fn open(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    project: u32,
    period: u64,
    budget: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, None, Refusal::NotReady, out);
    }
    let funder = Funder::Period { project, period };
    if domain.funding.contains_key(&funder) {
        return refused(to, None, Refusal::Duplicate, out);
    }
    // Monotonic identities prevent reintroducing a reset's old period.
    for (other, _) in &domain.funding {
        match *other {
            Funder::Period { project: p, period: old } => {
                if p == project && old >= period {
                    return refused(to, None, Refusal::Funding, out);
                }
            }
            Funder::Task(_) | Funder::Pool { .. } | Funder::Recurring { .. } => {}
        }
    }
    if domain.funding.len() == domain.funding.capacity() {
        return crate::capacity::refuse(
            domain,
            env,
            to,
            None,
            Refusal::Busy,
            crate::Capacity {
                project: Some(project),
                by: crate::Party::Deployment { project },
                action: crate::CapacityAction::Source { funder },
                cause: crate::CapacityCause::Funders { limit: env.limits.funders },
            },
            out,
        );
    }
    let record = FundingRecord {
        funder,
        parent: None,
        period: Some(crate::PeriodTimes { began: env.wall, next: None }),
        numbers: Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
        made: 0,
        closed: false,
    };
    assert!(domain.funding.insert(funder, record) == Ok(None), "period admitted");
    save_funding(domain, funder, out);
    retire(domain, out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) struct Carving {
    pub(crate) period: u64,
    pub(crate) budget: u64,
}

pub(crate) fn carve(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    project: u32,
    person: u64,
    carving: Carving,
    out: &mut Queue<Request>,
) {
    let Carving { period, budget } = carving;
    if !domain.ready() {
        return refused(to, None, Refusal::NotReady, out);
    }
    let funder = Funder::Pool { project, person, period };
    let parent = Funder::Period { project, period };
    if domain.funding.contains_key(&funder) {
        return refused(to, None, Refusal::Duplicate, out);
    }
    let Some(old) = domain.funding.get(&parent) else {
        return refused(to, None, Refusal::Funding, out);
    };
    let mut after = old.numbers;
    let Some(reserved) = after.reserved.checked_add(budget) else {
        return refused(to, None, Refusal::Funding, out);
    };
    after.reserved = reserved;
    if newer_period(domain, project, period) || !fits(domain, after) {
        return refused(to, None, Refusal::Funding, out);
    }
    if domain.funding.len() == domain.funding.capacity() {
        return crate::capacity::refuse(
            domain,
            env,
            to,
            None,
            Refusal::Busy,
            crate::Capacity {
                project: Some(project),
                by: crate::Party::Deployment { project },
                action: crate::CapacityAction::Source { funder },
                cause: crate::CapacityCause::Funders { limit: env.limits.funders },
            },
            out,
        );
    }
    let record = FundingRecord {
        funder,
        parent: Some(parent),
        period: None,
        numbers: Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
        made: 0,
        closed: false,
    };
    assert!(domain.funding.insert(funder, record) == Ok(None), "pool admitted");
    domain.funding.get_mut(&parent).expect("period admitted").numbers = after;
    save_funding(domain, parent, out);
    save_funding(domain, funder, out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn resize_period(
    domain: &mut Domain,
    to: ReplyTo,
    project: u32,
    period: u64,
    budget: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, None, Refusal::NotReady, out);
    }
    let funder = Funder::Period { project, period };
    let Some(row) = domain.funding.get(&funder) else {
        return refused(to, None, Refusal::Unknown, out);
    };
    let mut numbers = row.numbers;
    numbers.budget = budget;
    if newer_period(domain, project, period) || !fits(domain, numbers) {
        return refused(to, None, Refusal::Funding, out);
    }
    domain.funding.get_mut(&funder).expect("period preflighted").numbers = numbers;
    save_funding(domain, funder, out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn resize_pool(
    domain: &mut Domain,
    to: ReplyTo,
    project: u32,
    person: u64,
    period: u64,
    budget: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, None, Refusal::NotReady, out);
    }
    let funder = Funder::Pool { project, person, period };
    let parent = Funder::Period { project, period };
    let Some(pool) = domain.funding.get(&funder).copied() else {
        return refused(to, None, Refusal::Unknown, out);
    };
    let Some(period_record) = domain.funding.get(&parent).copied() else {
        return refused(to, None, Refusal::Funding, out);
    };
    if pool.parent != Some(parent) || newer_period(domain, project, period) {
        return refused(to, None, Refusal::Funding, out);
    }
    let mut next_pool = pool.numbers;
    next_pool.budget = budget;
    if !fits(domain, next_pool) {
        return refused(to, None, Refusal::Funding, out);
    }
    let mut next_period = period_record.numbers;
    let Some(released) = next_period.reserved.checked_sub(pool.numbers.budget) else {
        return refused(to, None, Refusal::Funding, out);
    };
    let Some(reserved) = released.checked_add(budget) else {
        return refused(to, None, Refusal::Funding, out);
    };
    next_period.reserved = reserved;
    if !fits(domain, next_period) {
        return refused(to, None, Refusal::Funding, out);
    }
    domain.funding.get_mut(&funder).expect("pool preflighted").numbers = next_pool;
    domain.funding.get_mut(&parent).expect("period preflighted").numbers = next_period;
    save_funding(domain, parent, out);
    save_funding(domain, funder, out);
    out.push(Request::Done { reply_to: to });
}

/// Reserve a recurring task's full per-period allotment from that project's period.
pub(crate) fn carve_recurring(
    domain: &mut Domain,
    project: u32,
    task: u64,
    period: u64,
    budget: u64,
    out: &mut Queue<Request>,
) -> bool {
    let funder = Funder::Recurring { project, task, period };
    let parent = Funder::Period { project, period };
    if domain.funding.contains_key(&funder) || domain.funding.len() == domain.funding.capacity() {
        return false;
    }
    let Some(old) = domain.funding.get(&parent) else { return false };
    let mut after = old.numbers;
    let Some(reserved) = after.reserved.checked_add(budget) else { return false };
    after.reserved = reserved;
    if newer_period(domain, project, period) || !fits(domain, after) {
        return false;
    }
    let record = FundingRecord {
        funder,
        parent: Some(parent),
        period: None,
        numbers: Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
        made: 1,
        closed: false,
    };
    assert!(domain.funding.insert(funder, record) == Ok(None), "recurring allotment admitted");
    domain.funding.get_mut(&parent).expect("period admitted").numbers = after;
    save_funding(domain, parent, out);
    save_funding(domain, funder, out);
    true
}

pub(crate) fn restore_funding(domain: &mut Domain, ledger: FundingRecord) -> Result<(), crate::RestoreCause> {
    assert!(
        !domain.funding.contains_key(&ledger.funder),
        "restore Ledger({:?}): duplicate ledger index",
        ledger.funder
    );
    crate::stored::fit::room(crate::RestoreBound::Funders, domain.funding.len(), domain.funding.capacity())?;
    crate::stored::fit::numbers(ledger.numbers)?;
    assert!(domain.funding.insert(ledger.funder, ledger) == Ok(None), "restored ledger admitted");
    Ok(())
}

pub(crate) fn newest_period(domain: &Domain, project: u32) -> Option<u64> {
    let mut newest: Option<u64> = None;
    for (funder, _) in &domain.funding {
        match *funder {
            Funder::Period { project: other, period } if other == project => {
                newest = Some(newest.unwrap_or(period).max(period));
            }
            Funder::Task(_) | Funder::Pool { .. } | Funder::Recurring { .. } | Funder::Period { .. } => {}
        }
    }
    newest
}

pub(crate) fn newer_period(domain: &Domain, project: u32, period: u64) -> bool {
    for (funder, _) in &domain.funding {
        match *funder {
            Funder::Period { project: other, period: next } if other == project && next > period => return true,
            Funder::Task(_) | Funder::Pool { .. } | Funder::Recurring { .. } | Funder::Period { .. } => {}
        }
    }
    false
}

pub(crate) use crate::retire::retire;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Period {
    pub(crate) project: u32,
    pub(crate) period: u64,
}

impl Period {
    pub(crate) const fn funder(self) -> Funder {
        Funder::Period { project: self.project, period: self.period }
    }
}

// The final period will eventually receive every still-open aggregate under
// it. Counting each live node's own/closed spend once bounds every intermediate
// task and pool posting as well. No accepted charge can overflow settlement.
pub(crate) fn original_period(domain: &Domain, number: u64) -> Option<Period> {
    let mut funder = record(domain, number)?.funder;
    for _ in 0..domain.names.len().checked_add(2)? {
        match funder {
            Funder::Task(number) => funder = record(domain, number)?.funder,
            Funder::Pool { .. } | Funder::Recurring { .. } => funder = domain.funding.get(&funder)?.parent?,
            Funder::Period { project, period } => return Some(Period { project, period }),
        }
    }
    None
}

/// Placement follows the requester tree across independently pool-funded tasks.
pub(crate) fn tree_period(domain: &Domain, mut number: u64) -> Option<Period> {
    for _ in 0..domain.names.len() {
        let row = record(domain, number)?;
        number = match row.funder {
            Funder::Task(funder) => funder,
            Funder::Pool { .. } => match row.requester {
                crate::Party::Task(parent) => parent,
                crate::Party::Person(_) | crate::Party::Deployment { .. } => return original_period(domain, number),
            },
            Funder::Period { .. } | Funder::Recurring { .. } => return original_period(domain, number),
        };
    }
    None
}

/// Lifetime tree allotment for the creator's placement period.
pub(crate) fn tree_made(domain: &Domain, creator: u64, root: u64) -> Option<u32> {
    let source = tree_period(domain, creator)?;
    let current = original_period(domain, root)?;
    if source == current {
        return Some(record(domain, root)?.made);
    }
    Some(domain.funding.get(&Funder::Recurring { project: source.project, task: root, period: source.period })?.made)
}

fn posting_period(domain: &Domain, number: u64) -> Option<Period> {
    if let Some(period) = original_period(domain, number)
        && domain.funding.contains_key(&period.funder())
    {
        return Some(period);
    }
    let project = record(domain, number)?.project;
    Some(Period { project, period: newest_period(domain, project)? })
}

pub(crate) fn representable(domain: &Domain, number: u64, delta: u64) -> bool {
    let Some(period) = posting_period(domain, number) else { return false };
    period_charge_fits(domain, period, delta)
}

pub(crate) fn period_charge_fits(domain: &Domain, period: Period, delta: u64) -> bool {
    let base = match domain.funding.get(&period.funder()) {
        Some(ledger) => match total(ledger.numbers) {
            Some(used) => used,
            None => return false,
        },
        None => 0, // A party acceptance can open the period with this decision.
    };
    let Some(mut eventual) = base.checked_add(delta) else {
        return false;
    };
    for (_, pool) in &domain.funding {
        if pool.parent == Some(period.funder()) {
            let Some(spent) = total(pool.numbers) else {
                return false;
            };
            let Some(sum) = eventual.checked_add(spent) else {
                return false;
            };
            eventual = sum;
        }
    }
    for (number, _) in &domain.names {
        if posting_period(domain, *number) == Some(period) {
            let Some(spent) = total(record(domain, *number).expect("live name").numbers) else {
                return false;
            };
            let Some(sum) = eventual.checked_add(spent) else {
                return false;
            };
            eventual = sum;
        }
    }
    true
}

fn below(domain: &Domain, number: u64, ancestor: u64, bound: u32) -> bool {
    let mut at = Some(number);
    for _ in 0..bound {
        let Some(number) = at else {
            return false;
        };
        if number == ancestor {
            return true;
        }
        at = match record(domain, number) {
            Some(task) => match task.requester {
                crate::Party::Task(parent) => Some(parent),
                crate::Party::Person(_) | crate::Party::Deployment { .. } => None,
            },
            None => None,
        };
    }
    false
}

fn mutable(phase: &crate::Phase) -> bool {
    match phase {
        crate::Phase::Waiting
        | crate::Phase::Active(_)
        | crate::Phase::Held { was: crate::Was::Waiting | crate::Was::Active(_), .. } => true,
        crate::Phase::Closing(_) | crate::Phase::Ended(_) | crate::Phase::Held { was: crate::Was::Closing(_), .. } => {
            false
        }
    }
}
