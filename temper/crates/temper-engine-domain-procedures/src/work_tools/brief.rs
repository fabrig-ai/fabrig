//! The caller facts for a Ways or Recipes section (temper/docs/design/domain/agent/tools-start.md, 5).
use super::{grant_fault, role, role_grant, work_recipes};
use jig_domain_core::ToolFamilies;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_domain_forge::{BriefGrant, BriefRecipe, BriefSource};
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_ways::work::offers::recipe_executor;

#[must_use]
pub fn start_brief(task: &tasks::RunContext, charter: tasks::Tools, forge: u16) -> Option<BriefSource> {
    if charter.0 & task.authority.tools.0 & ToolFamilies::JIG.delegate.0 == 0 {
        return None;
    }
    if role(task) {
        let grant = match role_grant(task) {
            Ok(None) => BriefGrant::ProjectDefault,
            Ok(Some(grant)) => BriefGrant::Named(grant.ways),
            Err(faults) => BriefGrant::Fault(grant_fault(&faults)),
        };
        return Some(BriefSource::Ways { project: task.project, grant });
    }
    let recipes = work_recipes(task)?;
    // Advisors and procedure agents belong to the work but are made along no recipe.
    let from = recipes.named(task.recipe.as_deref()?)?;
    let mut delegates = List::with_capacity(u32::try_from(from.delegates.len()).expect("bounded recipe edges"));
    for edge in &from.delegates {
        let recipe = recipes.named(&edge.recipe).expect("a held delegate edge names a recipe");
        delegates
            .push(BriefRecipe {
                name: recipe.name.clone(),
                subject: recipe_executor(recipe, forge, CHANGE_CODE).subject(),
                at_most: edge.at_most,
            })
            .expect("one line per delegate edge");
    }
    Some(BriefSource::Recipes { delegates: delegates.into_boxed() })
}
