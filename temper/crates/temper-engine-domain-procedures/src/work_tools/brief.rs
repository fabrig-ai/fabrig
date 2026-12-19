//! The caller facts for a Ways or Recipes section.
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

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::start_brief;
    use jig_domain_core::ToolFamilies;
    use jig_domain_core_vocabulary::tasks;
    use temper_engine_domain_forge::{BriefGrant, BriefRecipe, BriefSource};
    use temper_engine_domain_translate::CHANGE_CODE;
    use temper_engine_step_kit::goal_hold;

    const FORGE: u16 = 1;
    const WITH_DELEGATE: u64 = 1 << 20;

    fn recipe(name: &str, executor: tasks::RecipeExecutor, delegates: &[(&str, Option<u32>)]) -> tasks::Recipe {
        let mut recipe = goal_hold::holder(Box::new([])).recipes.expect("the goal's recipes").recipes[0].clone();
        recipe.name = name.as_bytes().into();
        recipe.template.executor = executor;
        recipe.delegates = delegates
            .iter()
            .map(|(name, at_most)| jig_domain_contract::recipes::Edge {
                recipe: name.as_bytes().into(),
                at_most: *at_most,
            })
            .collect();
        recipe
    }

    fn agent() -> tasks::RecipeExecutor {
        tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(5))
    }

    /// A task in work `nest`: `outer` delegates `inner`, `change` (at most 2) and `consult`.
    fn caller(held: Option<&str>) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        let work = row.recipes.as_mut().expect("the goal's recipes");
        work.name = b"nest".as_slice().into();
        work.recipes = Box::new([
            recipe("outer", agent(), &[("inner", None), ("change", Some(2)), ("consult", None)]),
            recipe("inner", agent(), &[]),
            recipe("change", tasks::RecipeExecutor::Procedure { connector: FORGE, code: CHANGE_CODE }, &[]),
            recipe("consult", tasks::RecipeExecutor::Person(tasks::PersonAddress::Person(1)), &[]),
        ]);
        row.recipe = held.map(|name| name.as_bytes().into());
        row.authority.tools = tasks::Tools(WITH_DELEGATE | ToolFamilies::JIG.delegate.0);
        row
    }

    fn standing(words: &[u8]) -> tasks::RunContext {
        let mut row = caller(None);
        row.ended_by = tasks::EndedBy::Standing;
        row.recipes = None;
        row.recipe = None;
        row.spec.words = words.into();
        row
    }

    fn edge(name: &str, subject: &'static str, at_most: Option<u32>) -> BriefRecipe {
        BriefRecipe { name: name.as_bytes().into(), subject: subject.as_bytes(), at_most }
    }

    fn named(names: &[&str]) -> BriefGrant {
        BriefGrant::Named(names.iter().map(|name| Box::from(name.as_bytes())).collect())
    }

    #[test]
    fn a_start_section_names_a_roles_grant_or_a_work_agents_recorded_edges_or_is_none() {
        let mut chat = caller(Some("outer"));
        chat.recipes.as_mut().expect("recipes").name = b"chat".as_slice().into();
        let mut without_tool = caller(Some("outer"));
        without_tool.authority.tools = tasks::Tools(WITH_DELEGATE);
        let mut role_without_tool = standing(b"Watch\n\nWays: goal\n");
        role_without_tool.authority.tools = tasks::Tools(WITH_DELEGATE);
        let mut outside = caller(Some("outer"));
        outside.recipe = Some(b"unrecorded".as_slice().into());
        for (what, task, expected) in vec![
            (
                "a role with a grant: its ways, in the grant's order",
                standing(b"Watch\n\nWays: land, ship, missing, gather, give\n"),
                Some(BriefSource::Ways { project: 1, grant: named(&["land", "ship", "missing", "gather", "give"]) }),
            ),
            (
                "a role with no grant: the project's default way",
                standing(b"Watch without a grant"),
                Some(BriefSource::Ways { project: 1, grant: BriefGrant::ProjectDefault }),
            ),
            (
                "a role whose grant does not read: where",
                standing(b"Watch\n\nMay tighten: llm\n"),
                Some(BriefSource::Ways {
                    project: 1,
                    grant: BriefGrant::Fault(b"line 3: `May tighten:` needs a `Ways:` line".as_slice().into()),
                }),
            ),
            (
                "an agent in work: the edges its recipe holds, each with its executor and cap",
                caller(Some("outer")),
                Some(BriefSource::Recipes {
                    delegates: Box::new([
                        edge("inner", "an agent", None),
                        edge("change", "a change", Some(2)),
                        edge("consult", "a person", None),
                    ]),
                }),
            ),
            (
                "a recipe that delegates none: no edges",
                caller(Some("inner")),
                Some(BriefSource::Recipes { delegates: Box::new([]) }),
            ),
            ("an advisor, made along no recipe", caller(None), None),
            ("a recipe the work does not hold", outside, None),
            ("a chat: its recipe is no work's", chat, None),
            ("a task whose charter lacks the delegate family", without_tool, None),
            ("a role whose charter lacks the delegate family", role_without_tool, None),
        ] {
            let charter = tasks::Tools(WITH_DELEGATE | ToolFamilies::JIG.delegate.0);
            assert_eq!(start_brief(&task, charter, FORGE), expected, "{what}");
        }
    }
}
