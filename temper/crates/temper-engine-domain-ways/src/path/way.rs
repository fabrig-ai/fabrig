//! The work's recorded path inputs (temper/docs/design/domain/forge/change/branch-path.md, 2.1).
use super::{
    Card, Opens,
    cards::{card, fact},
};
use crate::{RECIPE_CHANGE, RECIPE_LLM};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Charter, GATHERING, ProjectCharters, RECURRING};
use jig_domain_tasks::{EndedBy, Parameter, Recipe, RecipeCharter, RecipeExecutor, RecipeName, Recipes};
use skein_lib::{List, bytes};
use temper_protocol_temper_dir::{CharterScope, GateCharter, Into, WayChange, WayLlm, read_change, read_llm};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WayStart {
    pub(super) plan: Option<Plan>,
    pub(super) held: Box<[Landing]>,
    pub(super) base: Box<[Landing]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Plan {
    pub name: RecipeName,
    pub charter: GateCharter,
    pub models: Option<WayLlm>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Landing {
    pub name: RecipeName,
    pub change: WayChange,
    pub shared_gate: Option<usize>,
}

impl Landing {
    pub fn opens(&self) -> Opens {
        Opens::Recipe(self.name.clone())
    }
}

/// The work's start name comes from jig's work record, not from recipe order.
#[must_use]
pub fn way_start(
    recipes: &Recipes,
    start: &RecipeName,
    reviewer: Option<&Charter>,
    set: Option<&ProjectCharters>,
) -> Option<WayStart> {
    let start = recipes.named(start)?;
    let mut texts = List::uncapped();
    for recipe in &recipes.recipes {
        if let Some(text) = text(recipe, RECIPE_CHANGE) {
            let change = read_change(text).ok()?;
            let shared_gate = match reviewer {
                Some(reviewer) => shared_gate(&change, reviewer, set),
                None => None,
            };
            texts.push(Landing { name: recipe.name.clone(), change, shared_gate }).expect("recorded change texts");
        }
    }
    let mut held = List::uncapped();
    let mut base = List::uncapped();
    let start = if start.template.executor == (RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING }) {
        let goal = recipes.named(start.gathers.as_deref()?)?;
        if !holds_branch(goal) {
            return None;
        }
        goal
    } else {
        start
    };
    let plan = match &start.template.executor {
        RecipeExecutor::Procedure { code: crate::resolving::CHANGE_CODE, .. } => {
            let change = landing(texts.as_slice(), start)?;
            if change.change.into != Into::Base {
                return None;
            }
            base.push(change.clone()).expect("one starting change");
            None
        }
        RecipeExecutor::Person(_) | RecipeExecutor::Procedure { .. } => return None,
        RecipeExecutor::Agent(charter) => {
            let owns_branch = holds_branch(start);
            for edge in &start.delegates {
                if edge.at_most == Some(0) {
                    continue;
                }
                let child = recipes.named(&edge.recipe)?;
                match child.template.executor {
                    RecipeExecutor::Procedure { code: crate::resolving::CHANGE_CODE, .. } => {}
                    RecipeExecutor::Procedure { .. } | RecipeExecutor::Agent(_) | RecipeExecutor::Person(_) => continue,
                }
                let change = landing(texts.as_slice(), child)?;
                match change.change.into {
                    Into::Parent if owns_branch => held.push(change.clone()).expect("changes into the goal branch"),
                    Into::Base => base.push(change.clone()).expect("changes into the landing branch"),
                    Into::Parent => return None,
                }
            }
            if owns_branch {
                base.push(landing(texts.as_slice(), start)?.clone()).expect("the branch's own landing");
                let models = match text(start, RECIPE_LLM) {
                    Some(text) => Some(read_llm(text).ok()?),
                    None => None,
                };
                Some(Plan { name: start.name.clone(), charter: plan_charter(start, charter), models })
            } else {
                None
            }
        }
    };
    if base.is_empty() {
        return None;
    }
    Some(WayStart { plan, held: held.into_boxed(), base: base.into_boxed() })
}

fn holds_branch(recipe: &Recipe) -> bool {
    match recipe.template.flags.ended_by {
        EndedBy::Closer(closer) => closer.code == crate::resolving::GOAL_CLOSER_CODE,
        EndedBy::Result | EndedBy::Requester | EndedBy::Standing => false,
    }
}

fn plan_charter(recipe: &Recipe, charter: &RecipeCharter) -> GateCharter {
    let (name, scope) = match charter {
        // The stock held-branch recipe takes the deployment's goal charter.
        RecipeCharter::Deployment(_) => (b"goal".as_slice().into(), CharterScope::Deployment),
        RecipeCharter::Project(name) => (name.clone(), CharterScope::Project),
        RecipeCharter::Composed => (recipe.name.clone(), CharterScope::Composed),
    };
    GateCharter { name, scope }
}

fn text(recipe: &Recipe, number: u32) -> Option<&[u8]> {
    for parameter in &recipe.parameters {
        match parameter {
            Parameter::Bytes { name, value } if *name == number => return Some(value),
            Parameter::Bytes { .. } | Parameter::Number { .. } | Parameter::Resource { .. } => {}
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "step code scans the work's bounded recipes without a closure")]
fn landing<'a>(texts: &'a [Landing], recipe: &Recipe) -> Option<&'a Landing> {
    for text in texts {
        if text.name == recipe.name {
            return Some(text);
        }
    }
    None
}

/// The first eligible recipe can share the first covering floor review, never a repository check.
fn shared_gate(change: &WayChange, reviewer: &Charter, set: Option<&ProjectCharters>) -> Option<usize> {
    for (index, gate) in change.gates.iter().enumerate() {
        let separate = gate.lens.is_some() || gate.llm.is_some();
        if (!separate
            && gate.charter.scope == CharterScope::Deployment
            && reviewer.name.as_deref() == Some(gate.charter.name.as_ref()))
            || crate::work::change::copies_reviewer(&gate.charter, reviewer, set, separate)
        {
            return Some(index);
        }
    }
    None
}

pub(super) fn agent_card(charter: &GateCharter, models: Option<&WayLlm>, lens: Option<&[u8]>, who: &[u8]) -> Card {
    let value = match charter.scope {
        CharterScope::Project => bytes::concat(&[&charter.name, b", the project's"]),
        CharterScope::Deployment => bytes::concat(&[&charter.name, b", the deployment's"]),
        CharterScope::Composed => b"composed for this way".as_slice().into(),
    };
    let mut facts = List::with_capacity(3);
    facts.push(fact(b"Charter", &value)).expect("the recipe's charter");
    if let Some(models) = models
        && let Some(model) = &models.model
    {
        facts.push(fact(b"Model", model)).expect("the recipe's model");
    }
    if let Some(lens) = lens {
        facts.push(fact(b"Judges by", lens)).expect("the gate's lens");
    }
    card(who, &charter.name, facts.into_boxed())
}
