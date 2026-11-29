//! The work's recorded path inputs (temper/docs/design/domain/forge/change/branch-path.md, 2.1).
use super::{
    Card, Opens,
    cards::{card, fact},
};
use crate::{RECIPE_CHANGE, RECIPE_LLM};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Charter, GATHERING, ProjectCharters, RECURRING};
use jig_domain_tasks::{EndedBy, Parameter, Recipe, RecipeCharter, RecipeExecutor, RecipeName, Recipes};
use skein_lib::{List, Stack, bytes};
use temper_protocol_temper_dir::{CatchUp, CharterScope, GateCharter, Into, WayChange, WayLlm, read_change, read_llm};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WayStart {
    pub(super) held: Box<[Branch]>,
    pub(super) base: Box<[Landing]>,
}

impl WayStart {
    pub(super) fn plan(&self) -> Option<&Plan> {
        let (outer, inside) = self.held.split_last()?;
        match outer.kind {
            BranchKind::Goal => outer.plan.as_ref(),
            BranchKind::Milestone => inside.last()?.plan.as_ref(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BranchKind {
    Goal,
    Milestone,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Branch {
    pub kind: BranchKind,
    pub base: Option<BranchKind>,
    pub catch_up: CatchUp,
    pub landings: Box<[Landing]>,
    pub plan: Option<Plan>,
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
    pub branch: Option<BranchKind>,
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
            texts
                .push(Landing { name: recipe.name.clone(), change, shared_gate, branch: branch_kind(recipe) })
                .expect("recorded change texts");
        }
    }
    let start = if gathering(start) && branch_kind(start).is_none() {
        let goal = recipes.named(start.gathers.as_deref()?)?;
        if branch_kind(goal) != Some(BranchKind::Goal) {
            return None;
        }
        goal
    } else {
        start
    };
    let mut base = List::uncapped();
    let held = if let Some(kind) = branch_kind(start) {
        let own = landing(texts.as_slice(), start)?;
        if own.change.into != Into::Base {
            return None;
        }
        let held = branches(recipes, texts.as_slice(), start, kind, &mut base)?;
        base.push(own.clone()).expect("the outer branch's landing");
        held
    } else {
        match &start.template.executor {
            RecipeExecutor::Procedure { .. } if is_change(start) => {
                let change = landing(texts.as_slice(), start)?;
                if change.change.into != Into::Base {
                    return None;
                }
                base.push(change.clone()).expect("one starting change");
            }
            RecipeExecutor::Agent(_) => {
                for child in &children(recipes, start)? {
                    if is_change(child) {
                        let change = landing(texts.as_slice(), child)?;
                        if change.change.into != Into::Base {
                            return None;
                        }
                        base.push(change.clone()).expect("changes into the landing branch");
                    }
                }
            }
            RecipeExecutor::Person(_) | RecipeExecutor::Procedure { .. } => return None,
        }
        Box::default()
    };
    if base.is_empty() {
        return None;
    }
    Some(WayStart { held, base: base.into_boxed() })
}

fn gathering(recipe: &Recipe) -> bool {
    recipe.template.executor == (RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING })
}

fn is_change(recipe: &Recipe) -> bool {
    match recipe.template.executor {
        RecipeExecutor::Procedure { code: crate::resolving::CHANGE_CODE, .. } => !gathering(recipe),
        RecipeExecutor::Procedure { .. } | RecipeExecutor::Agent(_) | RecipeExecutor::Person(_) => false,
    }
}

fn branch_kind(recipe: &Recipe) -> Option<BranchKind> {
    if gathering(recipe) {
        // A gathering gets this text only when its way recipe declares `holds = ["branch"]`.
        // The record can describe that branch before its gathering uses the goal closer.
        return if text(recipe, RECIPE_CHANGE).is_some() { Some(BranchKind::Milestone) } else { None };
    }
    match recipe.template.flags.ended_by {
        EndedBy::Closer(closer) if closer.code == crate::resolving::GOAL_CLOSER_CODE => Some(BranchKind::Goal),
        EndedBy::Closer(_) | EndedBy::Result | EndedBy::Requester | EndedBy::Standing => None,
    }
}

fn children<'a>(recipes: &'a Recipes, recipe: &Recipe) -> Option<List<&'a Recipe>> {
    let mut children = List::uncapped();
    if gathering(recipe) {
        let child = recipes.named(recipe.gathers.as_deref()?)?;
        children.push(child).expect("the gathered recipe");
    } else {
        for edge in &recipe.delegates {
            if edge.at_most != Some(0) {
                children.push(recipes.named(&edge.recipe)?).expect("delegated recipes");
            }
        }
    }
    Some(children)
}

#[derive(Debug)]
struct Visit {
    recipe: RecipeName,
    kind: BranchKind,
    base: Option<BranchKind>,
    depth: u32,
}

fn branches(
    recipes: &Recipes,
    texts: &[Landing],
    start: &Recipe,
    kind: BranchKind,
    base: &mut List<Landing>,
) -> Option<Box<[Branch]>> {
    // The reader bounds the task tree at four levels; each level fans out by at most the recipe count.
    const LEVELS: u32 = 4;
    let count = u32::try_from(recipes.recipes.len()).ok()?;
    let visits = count.saturating_add(1).saturating_pow(LEVELS.saturating_sub(1));
    let mut pending = Stack::with_capacity(visits);
    pending.push(Visit { recipe: start.name.clone(), kind, base: None, depth: 1 }).expect("the outer branch");
    let mut held = List::uncapped();
    for _ in 0..visits {
        let Some(visit) = pending.pop() else { break };
        let recipe = recipes.named(&visit.recipe)?;
        let mut landings = List::uncapped();
        for child in &children(recipes, recipe)? {
            let change = if is_change(child) || branch_kind(child).is_some() {
                landing(texts, child)?
            } else {
                continue;
            };
            match change.change.into {
                Into::Parent => {
                    landings.push(change.clone()).expect("landings into this branch");
                    if let Some(kind) = change.branch {
                        if visit.depth == LEVELS {
                            return None;
                        }
                        pending
                            .push(Visit {
                                recipe: child.name.clone(),
                                kind,
                                base: Some(visit.kind),
                                depth: visit.depth.saturating_add(1),
                            })
                            .expect("branches within the task tree");
                    }
                }
                Into::Base if change.branch.is_none() => {
                    base.push(change.clone()).expect("direct landings into the base");
                }
                Into::Base => {}
            }
        }
        let plan = match &recipe.template.executor {
            RecipeExecutor::Agent(charter) => {
                let models = match text(recipe, RECIPE_LLM) {
                    Some(text) => Some(read_llm(text).ok()?),
                    None => None,
                };
                Some(Plan { name: recipe.name.clone(), charter: plan_charter(recipe, charter), models })
            }
            RecipeExecutor::Person(_) | RecipeExecutor::Procedure { .. } => None,
        };
        held.push(Branch {
            kind: visit.kind,
            base: visit.base,
            catch_up: landing(texts, recipe)?.change.catch_up,
            landings: landings.into_boxed(),
            plan,
        })
        .expect("a segment for each held branch");
    }
    // The stack visits the base before its children, last declaration first. Draw in the reverse order.
    let mut held = held.into_boxed();
    held.reverse();
    Some(held)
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
