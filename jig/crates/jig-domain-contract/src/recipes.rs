//! A work's application-given recipes (jig/docs/design/domain/tasks/recipes.md, 2–5).
use crate::ops::{Contract, Flags, LlmChoice, Parameter, PersonAddress, WakePolicy};
use alloc::boxed::Box;
use skein_lib::Duration;

pub type Name = Box<[u8]>;
pub type Parameters = Box<[Parameter]>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Recipes {
    pub name: Name,
    pub shown: Box<[u8]>,
    pub source: Box<[u8]>,
    pub revision: u64,
    pub parameters: Parameters,
    pub recipes: Box<[Recipe]>,
    pub origin: Option<WorkOrigin>,
}

/// Private snapshot of the source task at the start of this work.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkOrigin {
    pub task: u64,
    pub party: u64,
    pub title: Box<[u8]>,
}

pub const ORIGIN_TITLE_BYTES: u32 = 256;

/// The names of a work's recipe set, kept by its root when it ends.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkRecipes {
    pub name: Name,
    pub source: Box<[u8]>,
    pub revision: u64,
    pub shown: Box<[u8]>,
}

impl Recipes {
    #[must_use]
    pub fn names(&self) -> WorkRecipes {
        WorkRecipes {
            name: self.name.clone(),
            source: self.source.clone(),
            revision: self.revision,
            shown: self.shown.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Recipe {
    pub name: Name,
    pub template: RecipeTemplate,
    pub delegates: Box<[Edge]>,
    pub gathers: Option<Name>,
    pub kinds: Box<[u16]>,
    pub parameters: Parameters,
}

impl Recipe {
    /// The reference supplied by an agent recipe, if not by deployment number.
    #[must_use]
    pub fn charter_ref(&self, way: &[u8]) -> Option<CharterRef> {
        match &self.template.executor {
            RecipeExecutor::Agent(RecipeCharter::Project(name)) => Some(CharterRef::Project(name.clone())),
            RecipeExecutor::Agent(RecipeCharter::Composed) => {
                Some(CharterRef::Composed { way: Box::from(way), recipe: self.name.clone() })
            }
            RecipeExecutor::Agent(RecipeCharter::Deployment(_))
            | RecipeExecutor::Procedure { .. }
            | RecipeExecutor::Person(_) => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Edge {
    pub recipe: Name,
    pub at_most: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecipeTemplate {
    pub executor: RecipeExecutor,
    pub contract: Contract,
    pub shallower: u32,
    pub budget: TemplateBudget,
    pub deadline: TemplateDeadline,
    pub tracked: Option<u32>,
    pub flags: Flags,
    pub label: u32,
    pub grace: Option<Duration>,
    pub llm: Option<LlmChoice>,
    pub resources: Box<[Symbol]>,
    pub wake: Option<WakePolicy>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RecipeExecutor {
    Agent(RecipeCharter),
    Procedure { connector: u16, code: u32 },
    Person(PersonAddress),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RecipeCharter {
    Deployment(u32),
    Project(Name),
    Composed,
}

/// An explicit reference into a project's charter set.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CharterRef {
    Project(Name),
    Composed { way: Name, recipe: Name },
}

impl CharterRef {
    /// Bytes owned by the names, excluding the inline reference.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        match self {
            Self::Project(name) => Some(skein_lib::len_u64(name.len())),
            Self::Composed { way, recipe } => {
                skein_lib::len_u64(way.len()).checked_add(skein_lib::len_u64(recipe.len()))
            }
        }
    }
}

/// How a creation takes its budget from a template.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TemplateBudget {
    Amount(u64),
    AsAllowed { cap: Option<u64> },
    Given,
}

/// How a creation takes its deadline from a template.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TemplateDeadline {
    None,
    Span(Duration),
    Given,
}

/// A connector's symbol, resolved into a resource after the task has its number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Symbol {
    pub connector: u16,
    pub symbol: u16,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecipeFault {
    pub recipe: Option<Name>,
    pub why: InvalidRecipe,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InvalidRecipe {
    Name,
    ShownBound,
    ShownText,
    Source,
    Origin,
    Count,
    Duplicate,
    Parameters,
    Delegates,
    Gathers,
    Kinds,
    Template,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum MoveRefusal {
    Stale,
    Unknown,
    Missing(Name),
    Invalid(RecipeFault),
}

/// The byte bound for a charter, template or policy's name (jig/docs/design/domain/engine/settings.md, 1).
pub const NAME_BYTES: u32 = 32;
/// The byte bound for a work's recipe set display name (jig/docs/design/domain/tasks/recipes.md, 2).
pub const SHOWN_BYTES: u32 = 120;
/// The byte bound for a work's recipe source (jig/docs/design/domain/tasks/recipes.md, 2).
pub const SOURCE_BYTES: u32 = 256;

/// A name starts with a lowercase ASCII letter, followed by letters, digits or hyphens.
#[must_use]
pub fn is_name(bytes: &[u8]) -> bool {
    let Some((first, rest)) = bytes.split_first() else { return false };
    if !first.is_ascii_lowercase() || bytes.len() > skein_lib::usize_of(NAME_BYTES) {
        return false;
    }
    for byte in rest {
        if !byte.is_ascii_lowercase() && !byte.is_ascii_digit() && *byte != b'-' {
            return false;
        }
    }
    true
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecipeCount {
    pub recipe: Name,
    pub made: u32,
}

impl Recipes {
    /// Look up a recipe by its name within the work.
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code scans at most eight names without a closure")]
    pub fn named(&self, name: &[u8]) -> Option<&Recipe> {
        for recipe in self.recipes.iter().take(8) {
            if recipe.name.as_ref() == name {
                return Some(recipe);
            }
        }
        None
    }
}

impl InvalidRecipe {
    #[must_use]
    pub const fn words(self) -> &'static [u8] {
        match self {
            Self::Name => b"invalid name",
            Self::ShownBound => b"shown name exceeds its bound",
            Self::ShownText => b"shown name is not UTF-8",
            Self::Source => b"source exceeds its bound",
            Self::Origin => b"invalid work origin title",
            Self::Count => b"recipe count is outside 1 to 8",
            Self::Duplicate => b"repeated recipe name",
            Self::Parameters => b"invalid parameters",
            Self::Delegates => b"invalid delegation edges",
            Self::Gathers => b"invalid gathering edge",
            Self::Kinds => b"invalid alternate result kinds",
            Self::Template => b"invalid template",
        }
    }
}
