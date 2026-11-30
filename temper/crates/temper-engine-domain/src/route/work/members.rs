//! Route recipe assembly using the root's admitted owners.
use super::{Domain, Refusal};
pub(super) use members::settings;
pub(crate) use members::{Making, Member};
use skein_lib::Wall;
use temper_engine_domain_translate::members;

pub(super) fn assembly(domain: &Domain) -> members::Assembly<'_> {
    members::Assembly {
        core: domain.core(),
        forge: &domain.forge,
        connector: domain.config.forge_connector,
        tree_tasks: domain.limits.tasks.tree_tasks,
    }
}

pub(crate) fn make(
    domain: &Domain,
    wall: Wall,
    task: u64,
    recipe: Option<&[u8]>,
    values: Making<'_>,
) -> Result<Member, Refusal> {
    members::make(&assembly(domain), wall, task, recipe, values)
}
