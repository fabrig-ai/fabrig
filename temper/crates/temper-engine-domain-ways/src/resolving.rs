//! Resolve a judged way once, before the creation that records it (temper/docs/design/domain/ways/README.md, 3–6).
pub(crate) mod landing;
pub use landing::{ChangeResolving, CharterNames, loosens};
mod offer;
pub use offer::{capture_delegate_exit, capture_landing_exit, landing_offer_prompt};
mod template;
pub(crate) use template::{CHANGE_CODE, GOAL_CLOSER_CODE, gate_charter};

use alloc::boxed::Box;
use jig_domain_core_vocabulary::settings::templates::Template;
use jig_domain_core_vocabulary::tasks::{LlmChoice, Parameter, PersonAddress, Recipes, TemplateBudget};
use skein_lib::{Duration, List, Wall, usize_of};
use temper_protocol_reaches::{Classes, Subject};
use temper_protocol_temper_dir::{
    Approval, Executor, Holding, Landing, Name, Questions, Recipe, Way, WaysToml, stock_defaults, write_change,
    write_classes, write_landing, write_llm,
};

pub const WORK_CLASSES: u32 = 1;
pub const WORK_LANDING: u32 = 2;
pub const RECIPE_CHANGE: u32 = 1;
pub const RECIPE_LLM: u32 = 2;
pub const RECIPE_OFFERS: u32 = 3;

#[derive(Debug)]
pub struct Resolving<'a> {
    pub ways: Option<&'a WaysToml>,
    pub stock: bool,
    pub name: Name,
    pub source: Box<[u8]>,
    pub revision: u64,
    pub questions: Questions,
    /// The effective kind 8; the caller supplies Agents review when the project has no kind 8.
    pub classes: &'a Classes,
    pub values: &'a WorkValues,
    pub charters: &'a [Name],
    pub composed: &'a [(Name, Name)],
    pub deployment: &'a [(Name, u32)],
    /// The project's merged templates 1 (chat), 2 (goal) and 8 (milestone), with policy overrides applied.
    pub shapes: &'a [Template],
    pub text_bytes: u32,
    pub requester: PersonAddress,
    pub forge: u16,
}

impl Resolving<'_> {
    fn charter_names(&self) -> CharterNames<'_> {
        CharterNames { project: self.charters, composed: self.composed, deployment: self.deployment }
    }

    fn change(&self) -> ChangeResolving<'_> {
        ChangeResolving {
            ways: self.ways,
            stock: self.stock,
            questions: self.questions,
            values: self.values,
            charters: self.charter_names(),
        }
    }
}

/// A start's deadline override. Absolute walls belong to task authority, not to a recipe's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorkDeadline {
    Named,
    Span(Duration),
    At(Wall),
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorkValues {
    pub budget: Option<TemplateBudget>,
    pub deadline: Option<WorkDeadline>,
    pub priority: Option<u32>,
    /// The start checks and applies this choice against the bound charter, not the way.
    pub llm: Option<LlmChoice>,
    pub ci: Option<bool>,
    pub up_to_date: Option<bool>,
    pub approvals: Option<Box<[Approval]>>,
}

impl WorkValues {
    pub const EMPTY: Self =
        Self { budget: None, deadline: None, priority: None, llm: None, ci: None, up_to_date: None, approvals: None };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub recipes: Recipes,
    pub start: Name,
    pub approvals: Box<[Approval]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unresolved {
    NoCharter(Name),
    TooLarge,
    Approval(Approval),
}

/// Fill the record from a judged way and the values supplied at its start.
///
/// # Errors
/// A referenced charter is missing, a start approval is malformed, or text does not fit the record.
///
/// # Panics
/// The deployment must have supplied shapes 1, 2 and 8, each with its result-byte bound.
pub fn resolve(input: &Resolving<'_>, way: &Way) -> Result<Resolved, Unresolved> {
    let (stock, stock_tasks) = stock_defaults();
    let landing =
        Landing { ci: input.values.ci, up_to_date: input.values.up_to_date, approvals: input.values.approvals.clone() };
    check_approvals(landing.approvals.as_deref().unwrap_or_default())?;
    let parameters = Box::new([
        text(input, WORK_CLASSES, classes(input, way)?)?,
        text(input, WORK_LANDING, write_landing(&landing))?,
    ]);
    let mut recipes = List::with_capacity(8);
    let mut approvals = List::with_capacity(8 * 9 * 4);
    for row in &way.tasks {
        let template = template::resolve(input, row, row.name == way.start)?;
        let mut recipe_parameters = List::with_capacity(2);
        if row.executor == Executor::Change || row.holds == Some(Holding::Branch) {
            let change = landing::resolve(&input.change(), way, row, &stock, &stock_tasks)?;
            collect(&mut approvals, &change.landing.approvals);
            for rule in &change.rules {
                collect(&mut approvals, &rule.approvals);
            }
            recipe_parameters.push(text(input, RECIPE_CHANGE, write_change(&change))?).expect("one change text");
        }
        if let Executor::Agent { llm: Some(llm), .. } = &row.executor {
            recipe_parameters.push(text(input, RECIPE_LLM, write_llm(llm))?).expect("one models text");
        }
        let mut delegates = List::with_capacity(8);
        for edge in row.delegates.as_deref().unwrap_or_default() {
            let edge =
                jig_domain_core_vocabulary::tasks::recipes::Edge { recipe: edge.recipe.clone(), at_most: edge.at_most };
            delegates.push(edge).expect("the reader bounds the edges");
        }
        recipes
            .push(jig_domain_core_vocabulary::tasks::Recipe {
                name: row.name.clone(),
                template,
                delegates: delegates.into_boxed(),
                gathers: row.gathers.clone(),
                parameters: recipe_parameters.into_boxed(),
            })
            .expect("the reader bounds the recipes");
    }
    Ok(Resolved {
        recipes: Recipes {
            name: input.name.clone(),
            shown: way.headline.clone(),
            source: input.source.clone(),
            revision: input.revision,
            parameters,
            recipes: recipes.into_boxed(),
        },
        start: way.start.clone(),
        approvals: approvals.into_boxed(),
    })
}

/// Resolve the chat's own recipe. Its classes ask on every decision.
///
/// # Errors
/// A charter is missing or text does not fit the record.
///
/// # Panics
/// The deployment must have supplied shapes 1 and 2, each with its result-byte bound.
pub fn resolve_chat(input: &Resolving<'_>, chat: &Recipe) -> Result<Resolved, Unresolved> {
    let template = template::resolve(input, chat, true)?;
    let parameters: Box<[Parameter]> = match &chat.executor {
        Executor::Agent { llm: Some(llm), .. } => Box::new([text(input, RECIPE_LLM, write_llm(llm))?]),
        Executor::Agent { llm: None, .. } | Executor::Person | Executor::Gathering | Executor::Change => {
            Box::<[Parameter]>::default()
        }
    };
    let classes = write_classes(&Classes { items: Box::default(), sets: Box::default() });
    Ok(Resolved {
        recipes: Recipes {
            name: chat.name.clone(),
            shown: Box::new([]),
            source: input.source.clone(),
            revision: input.revision,
            parameters: Box::new([text(input, WORK_CLASSES, classes)?]),
            recipes: Box::new([jig_domain_core_vocabulary::tasks::Recipe {
                name: chat.name.clone(),
                template,
                delegates: Box::default(),
                gathers: None,
                parameters,
            }]),
        },
        start: chat.name.clone(),
        approvals: Box::default(),
    })
}

fn classes(input: &Resolving<'_>, way: &Way) -> Result<Box<[u8]>, Unresolved> {
    if let Some(classes) = &way.reaches {
        return Ok(write_classes(classes));
    }
    if let Some(ways) = input.ways
        && let Some(classes) = &ways.defaults.reaches
    {
        return Ok(write_classes(classes));
    }
    // Path-set classes are part of the floor, never of this work's classes.
    let mut items = List::with_capacity(20);
    for item in &input.classes.items {
        match item.subject {
            Subject::Kind(_) => {
                if items.push(item.clone()).is_err() {
                    return Err(Unresolved::TooLarge);
                }
            }
            Subject::Set(_) => {}
        }
    }
    let value = write_classes(&Classes { items: items.into_boxed(), sets: Box::default() });
    // A sparse kind 8 can have more narrow items than a whole work table can keep.
    if temper_protocol_temper_dir::read_classes(&value).is_err() {
        return Err(Unresolved::TooLarge);
    }
    Ok(value)
}

fn text(input: &Resolving<'_>, name: u32, value: Box<[u8]>) -> Result<Parameter, Unresolved> {
    if value.len() > usize_of(input.text_bytes) {
        return Err(Unresolved::TooLarge);
    }
    Ok(Parameter::Bytes { name, value })
}

fn check_approvals(approvals: &[Approval]) -> Result<(), Unresolved> {
    let mut roles = skein_lib::Set::with_capacity(4);
    for approval in approvals {
        if !(1..=16).contains(&approval.people) || roles.insert(approval.role) != Ok(true) {
            return Err(Unresolved::Approval(*approval));
        }
    }
    Ok(())
}

fn collect(all: &mut List<Approval>, from: &[Approval]) {
    for approval in from {
        all.push(*approval).expect("at most eight landings, each with nine lists of four approvals");
    }
}
