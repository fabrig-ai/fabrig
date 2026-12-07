//! Project periods from the root and person allotments from policy
//! (protocol/configuration-engine.md, 1; domain/authority-budgets.md, 1).

pub(crate) mod pools;

use crate::engine::{Peer, Request, application};
use crate::{Core, Limits, Output};
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Queue};

/// A changed spend keeps everything already spent or reserved (domain/authority-budgets.md, 1).
pub(crate) fn resized(spend: u64, numbers: tasks::Numbers) -> Option<u64> {
    let used = numbers.spent.checked_add(numbers.spent_below)?.checked_add(numbers.reserved)?;
    Some(spend.max(used))
}

/// What one policy edit resizes in its project's open period
/// (domain/authority-budgets.md, 1): the period's new budget, if its spend changed,
/// and each open pool of a party whose role's spend changed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Resize {
    pub(crate) period: Option<u64>,
    pub(crate) pools: List<PoolResize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PoolResize {
    pub(crate) person: u64,
    pub(crate) from: u64,
    pub(crate) to: u64,
}

impl Core {
    pub(crate) fn budgets_on(&self) -> bool {
        self.counters.deployment.budgets == jig_domain_contract::settings::Budgets::On
    }

    pub(crate) fn tell_budgets(&mut self) {
        let budgets = self.counters.deployment.budgets;
        self.authority.set_budgets(budgets);
        self.tasks.set_budgets(budgets);
    }

    /// Plan the open period and pools before committing any part of a policy edit.
    pub(crate) fn resize(
        &self,
        project: u32,
        before: &authority::Policy,
        after: &authority::Policy,
        limits: &Limits,
    ) -> Result<Resize, people::Refusal> {
        let arithmetic = people::Refusal::Limit { which: people::LimitKind::Arithmetic };
        let mut plan = Resize { period: None, pools: List::with_capacity(limits.people.holdings) };
        let period = self.period(project);
        let Some(row) = self.tasks.funding(tasks::Funder::Period { project, period }) else {
            return Ok(plan);
        };
        if before.period_spend != after.period_spend {
            plan.period = Some(resized(after.period_spend, row.numbers).ok_or(arithmetic.clone())?);
        }
        let mut increase = 0_i128;
        for role in &after.roles {
            let mut changed = false;
            for old in &before.roles {
                if old.number == role.number {
                    changed = old.period_spend != role.period_spend;
                }
            }
            if !changed {
                continue;
            }
            for holding in self.people.project_members(project).unwrap_or(&[]) {
                if holding.role.number() != role.number {
                    continue;
                }
                let person = holding.person;
                let Some(pool) = self.tasks.funding(tasks::Funder::Pool { project, person, period }) else {
                    continue;
                };
                let from = pool.numbers.budget;
                let to = resized(role.period_spend, pool.numbers).ok_or(arithmetic.clone())?;
                let delta = i128::from(to).checked_sub(i128::from(from)).ok_or(arithmetic.clone())?;
                increase = increase.checked_add(delta).ok_or(arithmetic.clone())?;
                plan.pools.push(PoolResize { person, from, to }).expect("at most the project's parties");
            }
        }
        let reserved = i128::from(row.numbers.reserved).checked_add(increase).ok_or(arithmetic.clone())?;
        if reserved < 0 {
            return Err(arithmetic);
        }
        let spent =
            i128::from(row.numbers.spent).checked_add(i128::from(row.numbers.spent_below)).ok_or(arithmetic.clone())?;
        let used = spent.checked_add(reserved).ok_or(arithmetic.clone())?;
        if self.budgets_on() && used > i128::from(plan.period.unwrap_or(row.numbers.budget)) {
            let Ok(needs) = u64::try_from(increase) else { return Err(arithmetic) };
            let left = row
                .numbers
                .budget
                .saturating_sub(row.numbers.spent)
                .saturating_sub(row.numbers.spent_below)
                .saturating_sub(row.numbers.reserved);
            return Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Budget { needs, left } });
        }
        // Spent is nonnegative, so a representable total also bounds the reservation.
        if u64::try_from(used).is_err() {
            return Err(arithmetic);
        }
        Ok(plan)
    }

    /// The latest period the root has opened for this project, restored with its ledger.
    #[must_use]
    pub fn period(&self, project: u32) -> u64 {
        let mut current = 0;
        for (funder, _) in self.tasks.funding_records() {
            match funder {
                tasks::Funder::Period { project: owner, period } => {
                    if *owner == project {
                        current = current.max(*period);
                    }
                }
                tasks::Funder::Pool { .. } | tasks::Funder::Recurring { .. } | tasks::Funder::Task(_) => {}
            }
        }
        current
    }
    pub(crate) fn tell_funding_period_change(
        &self,
        project: u32,
        number: u64,
        before: Option<tasks::PeriodTimes>,
        out: &mut Queue<Output>,
    ) {
        let Some(row) = self.tasks.funding(tasks::Funder::Period { project, period: number }) else { return };
        let Some(times) = row.period else { return };
        if before != Some(times)
            && let Some(period_spend) = self.funding_policy(project)
        {
            let period = application::FundingPeriod { number, began: times.began, next: times.next, period_spend };
            out.push(Output::Port(Request::Now(Peer::Application(application::Out::FundingPeriod {
                project,
                period,
            }))));
        }
    }

    pub(crate) fn funding_policy(&self, project: u32) -> Option<u64> {
        if project == people::DEPLOYMENT {
            return Some(self.authority.rules().period_spend);
        }
        Some(self.authority.policy(project)?.period_spend)
    }

    pub(crate) fn tell_funding_policy_change(&self, project: u32, before: Option<u64>, out: &mut Queue<Output>) {
        let period_spend = self.funding_policy(project);
        if before != period_spend {
            out.push(Output::Port(Request::Now(Peer::Application(application::Out::FundingPolicy {
                project,
                period_spend,
            }))));
        }
    }

    pub(crate) fn period_budget(&self, project: u32) -> u64 {
        match self.tasks.funding(tasks::Funder::Period { project, period: self.period(project) }) {
            Some(row) => row.numbers.budget,
            None if project == people::DEPLOYMENT => self.authority.rules().period_spend,
            None => 0,
        }
    }
    pub(crate) fn pool_budget(&self, project: u32, person: u64) -> u64 {
        if project == people::DEPLOYMENT {
            return self.authority.rules().ceiling.budget.spend;
        }
        match self.people.role(person, project) {
            Some(role) => match self.authority.role(project, role.number()) {
                Some(policy) => policy.period_spend,
                None => 0,
            },
            None => 0,
        }
    }
    /// A person's creating offer before a root takes its slot and level
    /// (jig/docs/design/domain/authority.md, 6). Admission still judges the batch.
    pub fn creating_offer(
        &self,
        project: u32,
        person: u64,
        tree_tasks: u32,
    ) -> Result<authority::Authority, people::Refusal> {
        let held = self.people.role(person, project);
        let role = held.ok_or(people::Refusal::Role { held })?;
        let policy = self.authority.role(project, role.number()).ok_or(people::Refusal::Role { held })?;
        let mut given = policy.authority.clone();
        given.models = self.authority.models(project, role.number()).expect("configured role policy");
        given.delegation.tasks = given.delegation.tasks.min(tree_tasks);
        let (_, pool) = self.person_pool(project, person);
        let ask = authority::PersonAsk {
            project,
            role: role.number(),
            pool: crate::translate::authority_numbers(pool),
            tasks_left: tree_tasks,
            request: authority::PersonRequest::Watch,
        };
        given.budget.spend = authority::as_allowed(&self.authority, &ask, 0, None);
        Ok(given)
    }

    /// The task's delegation context with only the executor kinds still held by
    /// the current rules and project ceilings, in stored order. A task in no
    /// project uses the rules alone. Nothing else is changed, including the
    /// task's stored authority (jig/docs/design/domain/authority.md, 6).
    #[must_use]
    pub fn handed_down(&self, task: u64) -> Option<tasks::DelegationContext> {
        let mut context = self.tasks.delegation(task)?;
        let kinds = &mut context.authority.delegation.kinds;
        if kinds.is_empty() {
            return Some(context);
        }
        let rules = self.authority.rules().ceiling.delegation.kinds.as_ref();
        let project = if context.project == authority::NO_PROJECT {
            rules
        } else if let Some(policy) = self.authority.policy(context.project) {
            policy.ceiling.delegation.kinds.as_ref()
        } else {
            &[]
        };
        let mut kept = List::with_capacity(u32::try_from(kinds.len()).expect("validated task executors"));
        for &kind in kinds.as_ref() {
            let executor = crate::translate::authority_executor(kind);
            if rules.contains(&executor) && project.contains(&executor) {
                kept.push(kind).expect("subset of the stored kinds");
            }
        }
        *kinds = kept.into_boxed();
        Some(context)
    }

    /// The most a person's next task can take from its role and remaining pool.
    pub(crate) fn creating_authority(
        &self,
        project: u32,
        person: u64,
        role: people::Role,
        tasks_left: u32,
    ) -> jig_domain_authority::Authority {
        let mut given = self.authority.role(project, role.number()).expect("configured role policy").authority.clone();
        given.models = self.authority.models(project, role.number()).expect("configured role policy");
        // An offer cannot grant the retired subscribe family from a kept role.
        let subscribe = self.settings.configured().tools.subscribe.0;
        if self.authority.rules().ceiling.tools.0 & subscribe == 0 {
            given.tools.0 &= !subscribe;
        }
        let (_, pool) = self.person_pool(project, person);
        given.delegation.tasks = given.delegation.tasks.min(tasks_left).saturating_sub(1);
        given.delegation.depth = given.delegation.depth.saturating_sub(1);
        let ask = jig_domain_authority::PersonAsk {
            project,
            role: role.number(),
            pool: crate::translate::authority_numbers(pool),
            tasks_left,
            request: jig_domain_authority::PersonRequest::Watch,
        };
        given.budget.spend = jig_domain_authority::as_allowed(&self.authority, &ask, 0, None);
        given
    }
}

#[cfg(test)]
mod tests {
    use super::resized;
    use jig_domain_tasks::Numbers;

    #[test]
    fn a_resized_budget_keeps_used_funds_and_checks_both_additions() {
        let mut numbers = Numbers { budget: u64::MAX, spent: u64::MAX - 2, spent_below: 1, reserved: 1 };
        assert_eq!(resized(0, numbers), Some(u64::MAX));
        numbers.reserved = 2;
        assert_eq!(resized(0, numbers), None);
        numbers.spent_below = 3;
        numbers.reserved = 0;
        assert_eq!(resized(0, numbers), None);
        numbers = Numbers { budget: 100, spent: 10, spent_below: 20, reserved: 30 };
        assert_eq!(resized(200, numbers), Some(200));
        assert_eq!(resized(60, numbers), Some(60));
        assert_eq!(resized(59, numbers), Some(60));
    }
}
