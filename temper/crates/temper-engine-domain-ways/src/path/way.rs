//! The work's recorded path inputs (temper/docs/design/domain/forge/change/branch-path.md, 2.1).
use super::{
    Agent, Card, Fact, Inputs, Opens,
    cards::{card, fact, model_fact},
};
use crate::resolving::{gate_charter, landing};
use crate::work::change::{ReviewerWords, charter_files, copies_reviewer};
use crate::{RECIPE_CHANGE, RECIPE_LLM, WorkValues};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks::{
    EndedBy, Parameter, Recipe, RecipeCharter, RecipeExecutor, RecipeName, Recipes,
};
use jig_domain_core_vocabulary::{Charter, GATHERING, ProjectCharter, ProjectCharters, RECURRING};
use skein_lib::{List, Stack, bytes};
use temper_protocol_temper_dir::{
    self as dir, AgentCharter, CatchUp, CharterScope, Executor, FloorReviewer, GateCharter, Holding, Into, Producer,
    WayChange, WayLlm, read_change, read_llm, stock_defaults,
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WayStart {
    pub(super) held: Box<[Branch]>,
    pub(super) base: Box<[Landing]>,
    pub(super) gathered: Option<RecipeName>,
    pub(super) handed: bool,
    project_settings: Box<[SettingsName]>,
    composed_settings: Box<[SettingsName]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct SettingsName {
    name: Box<[u8]>,
    settings: Box<[u8]>,
}

impl WayStart {
    /// Nested branch recipes reached from this work's start, in drawing order.
    #[must_use]
    pub fn nested_recipes(&self) -> Box<[&[u8]]> {
        let mut names = List::uncapped();
        for branch in &self.held {
            let name = branch.name.as_ref();
            if branch.base.is_some() && !names.as_slice().contains(&name) {
                names.push(name).expect("one name per nested recipe");
            }
        }
        names.into_boxed()
    }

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
    pub name: RecipeName,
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
    pub producer: Option<RecipeName>,
    pub change: WayChange,
    pub shared_gate: Option<usize>,
    pub branch: Option<BranchKind>,
}

impl Landing {
    pub(super) fn capped_alias(&self) -> Option<usize> {
        let index = self.shared_gate?;
        self.change.gates.get(index)?.max_verdicts?;
        Some(index)
    }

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
    #[expect(clippy::manual_map, reason = "step code builds the optional review words without a closure")]
    let reviewer = if let Some(charter) = reviewer { Some(ReviewerWords::of(charter)) } else { None };
    let charters = charter_files(set);
    let mut route = List::uncapped();
    for recipe in &recipes.recipes {
        let kind = branch_kind(recipe);
        let change = if let Some(text) = text(recipe, RECIPE_CHANGE) { Some(read_change(text).ok()?) } else { None };
        let agent = match &recipe.template.executor {
            RecipeExecutor::Agent(charter) if kind.is_some() => {
                let models = if let Some(text) = text(recipe, RECIPE_LLM) { Some(read_llm(text).ok()?) } else { None };
                Some(Plan { name: recipe.name.clone(), charter: plan_charter(recipe, charter), models })
            }
            RecipeExecutor::Agent(_) | RecipeExecutor::Person(_) | RecipeExecutor::Procedure { .. } => None,
        };
        let gathering = gathering(recipe);
        let mut children = List::uncapped();
        if gathering {
            if let Some(child) = recipe.gathers.as_deref() {
                children.push(child).expect("the gathered recipe");
            }
        } else {
            for edge in &recipe.delegates {
                if edge.at_most != Some(0) {
                    children.push(edge.recipe.as_ref()).expect("delegated recipes");
                }
            }
        }
        route
            .push(RouteRecipe {
                name: &recipe.name,
                kind,
                children: children.into_boxed(),
                plan: agent,
                gathering,
                agent: matches_agent(&recipe.template.executor),
                change: is_change(recipe),
                landing: make_landing(&recipe.name, kind, change, reviewer.as_ref(), charters, None),
            })
            .expect("recorded recipes");
    }
    let mut start = from_route(route.as_slice(), start)?;
    start.project_settings = project_settings(charters);
    if let Some(set) = set {
        let mut settings = List::uncapped();
        for charter in &set.composed {
            if charter.way == recipes.name {
                settings
                    .push(SettingsName { name: charter.recipe.clone(), settings: charter.settings.clone() })
                    .expect("compositions in the charter set");
            }
        }
        start.composed_settings = settings.into_boxed();
    }
    Some(start)
}

fn matches_agent(executor: &RecipeExecutor) -> bool {
    match executor {
        RecipeExecutor::Agent(_) => true,
        RecipeExecutor::Person(_) | RecipeExecutor::Procedure { .. } => false,
    }
}

/// Derive the same work start from a candidate way and its tree's defaults, before it has a record.
#[must_use]
pub fn candidate_start(
    way: &dir::Way,
    ways: &dir::WaysToml,
    reviewer: Option<&FloorReviewer>,
    charters: &[ProjectCharter],
) -> Option<WayStart> {
    #[expect(clippy::manual_map, reason = "step code builds the optional review words without a closure")]
    let reviewer = if let Some(reviewer) = reviewer {
        Some(ReviewerWords {
            name: reviewer.name.as_deref(),
            instructions: &reviewer.instructions,
            parts: &reviewer.parts,
        })
    } else {
        None
    };
    let (stock, stock_tasks) = stock_defaults();
    let inputs =
        landing::Inputs { way, ways: Some(ways), stock_way: false, values: &WorkValues::EMPTY, bindings: None };
    let mut route = List::uncapped();
    for recipe in &way.tasks {
        let (gathering, agent, change) = match &recipe.executor {
            Executor::Gathering => (true, false, false),
            Executor::Agent { .. } => (false, true, false),
            Executor::Change => (false, false, true),
            Executor::Person => (false, false, false),
        };
        let kind = if recipe.holds == Some(Holding::Branch) {
            Some(if gathering { BranchKind::Milestone } else { BranchKind::Goal })
        } else {
            None
        };
        let mut children = List::uncapped();
        if gathering {
            children.push(recipe.gathers.as_deref()?).expect("the gathered recipe");
        } else {
            for edge in recipe.delegates.as_deref().unwrap_or_default() {
                if edge.at_most != Some(0) {
                    children.push(edge.recipe.as_ref()).expect("delegated recipes");
                }
            }
        }
        let text = if change || kind.is_some() {
            Some(landing::resolve_with(&inputs, recipe, &stock, &stock_tasks).ok()?)
        } else {
            None
        };
        let plan = match &recipe.executor {
            Executor::Agent { llm, .. } if kind.is_some() => Some(Plan {
                name: recipe.name.clone(),
                charter: gate_charter(None, &way.name, recipe, false).ok()?,
                models: llm.clone(),
            }),
            Executor::Agent { .. } | Executor::Gathering | Executor::Change | Executor::Person => None,
        };
        route
            .push(RouteRecipe {
                name: &recipe.name,
                kind,
                children: children.into_boxed(),
                plan,
                gathering,
                agent,
                change,
                landing: make_landing(
                    &recipe.name,
                    kind,
                    text,
                    reviewer.as_ref(),
                    charters,
                    match &recipe.producer {
                        Some(Producer::Recipe(name)) => Some(name.clone()),
                        Some(Producer::Handed) | None => None,
                    },
                ),
            })
            .expect("parsed recipes");
    }
    let mut start = from_route(route.as_slice(), &way.start)?;
    start.project_settings = project_settings(charters);
    let mut composed = List::uncapped();
    for recipe in &way.tasks {
        if let Executor::Agent { charter: AgentCharter::Composed { instructions, .. }, settings, .. } = &recipe.executor
        {
            let first = if let Some(name) = instructions.first() {
                named_settings(&start.project_settings, name)
            } else {
                None
            };
            if let Some(settings) = settings.as_deref().or(first) {
                composed
                    .push(SettingsName { name: recipe.name.clone(), settings: settings.into() })
                    .expect("compositions in the way");
            }
        }
    }
    start.composed_settings = composed.into_boxed();
    Some(start)
}

fn project_settings(charters: &[ProjectCharter]) -> Box<[SettingsName]> {
    let mut settings = List::uncapped();
    for charter in charters {
        settings
            .push(SettingsName { name: charter.name.clone(), settings: charter.settings.clone() })
            .expect("the tree bounds its charters");
    }
    settings.into_boxed()
}

fn named_settings<'a>(all: &'a [SettingsName], name: &[u8]) -> Option<&'a [u8]> {
    for item in all {
        if item.name.as_ref() == name {
            return Some(&item.settings);
        }
    }
    None
}

#[derive(Debug)]
struct RouteRecipe<'a> {
    name: &'a [u8],
    kind: Option<BranchKind>,
    children: Box<[&'a [u8]]>,
    plan: Option<Plan>,
    gathering: bool,
    agent: bool,
    change: bool,
    landing: Option<Landing>,
}

fn make_landing(
    name: &[u8],
    kind: Option<BranchKind>,
    change: Option<WayChange>,
    reviewer: Option<&ReviewerWords<'_>>,
    charters: &[ProjectCharter],
    producer: Option<RecipeName>,
) -> Option<Landing> {
    let change = change?;
    let shared_gate = match reviewer {
        Some(reviewer) => shared_gate(&change, reviewer, charters),
        None => None,
    };
    Some(Landing { name: name.into(), producer, change, shared_gate, branch: kind })
}

#[expect(clippy::manual_find, reason = "step code scans the bounded recipes without a closure")]
fn named<'a>(route: &'a [RouteRecipe<'_>], name: &[u8]) -> Option<&'a RouteRecipe<'a>> {
    for recipe in route {
        if recipe.name == name {
            return Some(recipe);
        }
    }
    None
}

fn from_route(route: &[RouteRecipe<'_>], start: &[u8]) -> Option<WayStart> {
    let start = named(route, start)?;
    let gathered = if start.gathering { Some(RecipeName::from(*start.children.first()?)) } else { None };
    let start = if let (Some(recipe), None) = (&gathered, start.kind) {
        let goal = named(route, recipe)?;
        if goal.kind != Some(BranchKind::Goal) {
            return None;
        }
        goal
    } else {
        start
    };
    let mut base = List::uncapped();
    let held = if let Some(kind) = start.kind {
        let own = start.landing.as_ref()?;
        if own.change.into != Into::Base {
            return None;
        }
        let held = branches(route, start, kind, &mut base)?;
        base.push(own.clone()).expect("the outer branch's landing");
        held
    } else {
        if start.change {
            let change = start.landing.as_ref()?;
            if change.change.into != Into::Base {
                return None;
            }
            base.push(change.clone()).expect("one starting change");
        } else if start.agent {
            for child in &start.children {
                let child = named(route, child)?;
                if child.change {
                    let change = child.landing.as_ref()?;
                    if change.change.into != Into::Base {
                        return None;
                    }
                    base.push(change.clone()).expect("changes into the landing branch");
                }
            }
        }
        Box::default()
    };
    if base.is_empty() {
        return None;
    }
    let handed = if let Some(landing) = &start.landing { start.change && landing.change.handed } else { false };
    Some(WayStart {
        held,
        base: base.into_boxed(),
        gathered,
        handed,
        project_settings: Box::default(),
        composed_settings: Box::default(),
    })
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

#[derive(Debug)]
struct Visit {
    recipe: RecipeName,
    kind: BranchKind,
    base: Option<BranchKind>,
    depth: u32,
}

fn branches(
    route: &[RouteRecipe<'_>],
    start: &RouteRecipe<'_>,
    kind: BranchKind,
    base: &mut List<Landing>,
) -> Option<Box<[Branch]>> {
    // The reader bounds the task tree at four levels; each level fans out by at most the recipe count.
    const LEVELS: u32 = 4;
    let count = u32::try_from(route.len()).ok()?;
    let visits = count.saturating_add(1).saturating_pow(LEVELS.saturating_sub(1));
    let mut pending = Stack::with_capacity(visits);
    pending.push(Visit { recipe: start.name.into(), kind, base: None, depth: 1 }).expect("the outer branch");
    let mut held = List::uncapped();
    for _ in 0..visits {
        let Some(visit) = pending.pop() else { break };
        let recipe = named(route, &visit.recipe)?;
        let mut landings = List::uncapped();
        for child in &recipe.children {
            let child = named(route, child)?;
            let change = if child.change || child.kind.is_some() {
                child.landing.as_ref()?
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
                                recipe: child.name.into(),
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
        held.push(Branch {
            name: recipe.name.into(),
            kind: visit.kind,
            base: visit.base,
            catch_up: recipe.landing.as_ref()?.change.catch_up,
            landings: landings.into_boxed(),
            plan: recipe.plan.clone(),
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

/// The first eligible recipe can share the first covering floor review, never a repository check.
fn shared_gate(change: &WayChange, reviewer: &ReviewerWords<'_>, charters: &[ProjectCharter]) -> Option<usize> {
    for (index, gate) in change.gates.iter().enumerate() {
        let separate = gate.lens.is_some() || gate.llm.is_some();
        if (!separate && gate.charter.scope == CharterScope::Deployment && reviewer.name == Some(&gate.charter.name))
            || copies_reviewer(&gate.charter, reviewer, charters, separate)
        {
            return Some(index);
        }
    }
    None
}

pub(super) fn agent_card(
    inputs: &Inputs,
    charter: &GateCharter,
    models: Option<&WayLlm>,
    who: &[u8],
    line: &[u8],
) -> Card {
    let fallback = named_model(inputs, charter);
    card(who, &charter.name, model_facts(models, fallback), line)
}

fn model_facts(models: Option<&WayLlm>, fallback: Option<&Fact>) -> Box<[Fact]> {
    if let Some(models) = models
        && let Some(model) = &models.model
    {
        let value = if let Some(effort) = &models.effort {
            bytes::concat(&[model, " · ".as_bytes(), effort])
        } else {
            model.clone()
        };
        return Box::new([fact(b"Model", &value)]);
    }
    if let Some(fallback) = fallback {
        return Box::new([fallback.clone()]);
    }
    Box::default()
}

fn named_model<'a>(inputs: &'a Inputs, charter: &GateCharter) -> Option<&'a Fact> {
    let start = match &inputs.start {
        super::Start::Way(start) => Some(start.as_ref()),
        super::Start::Chat | super::Start::Goal { .. } => None,
    };
    let name = charter.name.as_ref();
    let settings = match charter.scope {
        CharterScope::Project => {
            if let Some(start) = start {
                named_settings(&start.project_settings, name).unwrap_or(name)
            } else {
                name
            }
        }
        CharterScope::Deployment => name,
        CharterScope::Composed => named_settings(&start?.composed_settings, name)?,
    };
    for model in &inputs.models {
        if model.name.as_ref() == settings {
            return Some(&model.fact);
        }
    }
    None
}

/// A chat recipe can override the model from its charter's settings.
pub(super) fn project_chat_card(
    recipe: &dir::Recipe,
    chat: Option<&Agent>,
    who: &[u8],
    line: &[u8],
) -> Option<(Opens, Card)> {
    let Executor::Agent { llm, .. } = &recipe.executor else { return None };
    let charter = gate_charter(None, &recipe.name, recipe, false).ok()?;
    #[expect(clippy::manual_map, reason = "step code makes the optional agent explicit without callbacks")]
    let fallback = if let Some(agent) = chat { Some(model_fact(agent)) } else { None };
    let card = card(who, &charter.name, model_facts(llm.as_ref(), fallback.as_ref()), line);
    let opens = if let Some(chat) = chat { Opens::Charter(chat.charter) } else { Opens::Recipe(recipe.name.clone()) };
    Some((opens, card))
}
