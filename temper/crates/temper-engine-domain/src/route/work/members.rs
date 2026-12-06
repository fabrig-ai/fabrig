//! The root supplies the currently kept work and model facts to the member builder.
use super::{Domain, Refusal, tasks};
use skein_lib::Wall;
use temper_engine_domain_procedures::work_members::{self, Inputs};
pub(crate) use temper_engine_domain_procedures::work_members::{Making, Member};
pub(crate) use temper_engine_domain_ways::work::Delegates;

pub(in crate::route) fn inputs(domain: &Domain) -> Inputs<'_> {
    Inputs {
        forge: &domain.forge,
        settings: &domain.work_settings,
        models: &domain.models,
        model_offer: &[],
        connector: domain.config.forge_connector,
    }
}

pub(crate) fn make(
    domain: &Domain,
    wall: Wall,
    row: &tasks::RunContext,
    recipe: Option<&[u8]>,
    values: Making<'_>,
    executor: Delegates,
) -> Result<Member, Refusal> {
    work_members::make(inputs(domain), wall, row, recipe, values, executor)
}

pub(crate) fn gather(
    domain: &Domain,
    wall: Wall,
    row: &tasks::RunContext,
    values: Making<'_>,
) -> Result<Member, Refusal> {
    work_members::gather(inputs(domain), wall, row, values)
}

pub(super) fn fill(
    domain: &Domain,
    wall: Wall,
    values: Making<'_>,
    parent: Option<&tasks::RunContext>,
    recipes: &tasks::Recipes,
    recipe: &tasks::Recipe,
) -> Result<Member, Refusal> {
    work_members::fill(inputs(domain), wall, values, parent, recipes, recipe)
}
