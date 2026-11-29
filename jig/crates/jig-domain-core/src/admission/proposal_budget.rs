//! Resolve an application-made gathering proposal's budget from its stored root recipe
//! (jig/docs/design/domain/authority-budgets.md, 1).
use crate::Core;
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;

fn gathering_recipe<'a>(
    executor: tasks::Executor,
    name: Option<&[u8]>,
    recipes: Option<&'a tasks::Recipes>,
) -> Option<&'a tasks::Recipe> {
    if executor != (tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING }) {
        return None;
    }
    recipes?.named(name?)
}

/// A gathering expanded by the application still uses the writing tool that asked for it.
pub(crate) fn proposed_gathering(batch: &[crate::Delegate], as_holder: bool) -> Option<&tasks::Recipe> {
    if !as_holder {
        return None;
    }
    let [member] = batch else { return None };
    gathering_recipe(member.executor, member.recipe.as_deref(), member.recipes.as_deref())
}

pub(super) fn root(action: &tasks::ProposalAction, as_holder: bool) -> Option<(&tasks::New, tasks::TemplateBudget)> {
    if !as_holder {
        return None;
    }
    let tasks::ProposalAction::Batch(batch) = action else { return None };
    let [member] = batch.as_ref() else { return None };
    let recipe = gathering_recipe(member.executor, member.recipe.as_deref(), member.recipes.as_deref())?;
    Some((member, recipe.template.budget))
}

impl Core {
    pub(crate) fn resolve_proposal_budget(
        &self,
        action: &tasks::ProposalAction,
        as_holder: bool,
        person: u64,
        role: people::Role,
    ) -> Result<Option<people::Given>, people::Refusal> {
        let Some((member, budget)) = root(action, as_holder) else { return Ok(None) };
        let amount = match budget {
            tasks::TemplateBudget::Amount(amount) => amount,
            tasks::TemplateBudget::Given | tasks::TemplateBudget::AsAllowed { .. } => {
                let (_, pool) = self.person_pool(member.project, person);
                let ask = authority::PersonAsk {
                    project: member.project,
                    role: role.number(),
                    pool: crate::translate::authority_numbers(pool),
                    tasks_left: 0,
                    request: authority::PersonRequest::Create(Box::new([])),
                };
                self.person_as_allowed(&ask, 0, None)?
            }
        };
        Ok(Some(people::Given { task: member.number, amount }))
    }
}
