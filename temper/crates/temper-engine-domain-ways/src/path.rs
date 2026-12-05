//! A branch's path (temper/docs/design/domain/forge/change/branch-path.md).
use alloc::boxed::Box;
mod approvals;
pub(crate) mod cards;
mod derive;
mod rows;
mod rules;
mod scopes;
mod way;
pub use approvals::approval_words;
pub use rows::{PathRule, PathRules, rules_by_path};
pub use scopes::{by_path, set_names};
pub use way::{WayStart, candidate_start, way_start};
/// Who acts at a stop (domain/forge/change/branch-path.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Actor {
    Person,
    Agent,
    Code,
    Bar,
}

/// What a stop is, one per kind of step (temper/docs/design/domain/forge/change/branch-path.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    Ask,
    Draft,
    Plan,
    Produce,
    ProduceMany,
    Check,
    Review,
    Repair,
    Approve,
    Conflict,
    Resolve,
    Merge,
    CatchUp,
    Prepare,
    Prove,
    Turn,
    Verify,
    Branch,
    Design,
    CloseOut,
}

/// What a stop opens.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Opens {
    Nothing,
    Charter(u32),
    Recipe(Box<[u8]>),
    /// kind 1 for a rule of scope 0, else kind 2.
    Rule {
        kind: u32,
        scope: u32,
        number: u32,
    },
    Gate {
        number: u32,
        charter: u32,
    },
    Tier(Box<[u8]>),
    Queue,
    Turn,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Fact {
    pub label: Box<[u8]>,
    pub value: Box<[u8]>,
}

/// A stop's card (8.13, *A stop's card*): at most `FACTS` facts.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Card {
    pub who: Box<[u8]>,
    pub name: Box<[u8]>,
    pub facts: Box<[Fact]>,
    pub line: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Stop {
    pub actor: Actor,
    pub step: Step,
    pub words: Box<[u8]>,
    pub opens: Opens,
    pub card: Card,
    pub needed: bool,
    pub over: Box<[u8]>,
}

/// The half-open range of stops each gathered piece runs, and its recipe name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Gathered {
    pub first: u32,
    pub end: u32,
    pub recipe: Box<[u8]>,
}

/// `repository` is `OWNER/NAME`, none for a project with no repository.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Path {
    pub repository: Option<Box<[u8]>>,
    pub branch: Box<[u8]>,
    pub stops: Box<[Stop]>,
    pub gathered: Option<Gathered>,
}

pub const STOPS: usize = 24; // a nonnested path's most stops, including stock ways shown by clients
pub const NESTED_STOPS: usize = 32; // a path with a branch into its parent's
pub const FACTS: usize = 4; // a card's most facts
pub const OVER: usize = 16;
pub const WORDS: usize = 64; // a stop's words' most bytes
pub const WHO: usize = 128; // a card's `who`
pub const NAME: usize = 64; // a card's `name`
pub const LABEL: usize = 32; // a fact's label
pub const VALUE: usize = 128; // a fact's value, but an agent's "Asked to"
pub const ASKED: usize = 184; // an agent's "Asked to", its quotes included

impl Stop {
    /// Compare the drawn stop, ignoring its card.
    #[must_use]
    pub fn same(&self, other: &Stop) -> bool {
        self.actor == other.actor
            && self.step == other.step
            && self.words == other.words
            && self.opens == other.opens
            && self.needed == other.needed
            && self.over == other.over
    }
}
impl Path {
    /// Compare every drawn stop in order, ignoring repository, branch and cards.
    #[must_use]
    pub fn same(&self, other: &Path) -> bool {
        if self.stops.len() != other.stops.len() {
            return false;
        }
        for (own, other) in self.stops.iter().zip(other.stops.iter()) {
            if !own.same(other) {
                return false;
            }
        }
        true
    }
}

/// How work starts: the project's template or the work's own recipes.
/// See temper/docs/design/domain/forge/change/branch-path.md.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Start {
    Chat,
    /// A goal: its template's charter, and the template's work, kind 11.
    Goal {
        charter: u32,
        design: bool,
        close_out: bool,
    },
    Way(Box<WayStart>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tier {
    pub name: Box<[u8]>,
    pub follows: temper_engine_domain_forge_vocabulary::Follows,
    pub description: Box<[u8]>,
}

/// The repository the path is over, as the forge holds it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Repository {
    pub host: Box<[u8]>, // the forge's host, as `covers_branch` takes it
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub ci: bool,                    // adopted with CI
    pub checks: Box<[u32]>,          // its checks, for a repository adopted without CI
    pub contexts: Box<[Box<[u8]>]>,  // the landing branch's required checks, as the forge's protection holds them
    pub workflows: Box<[Box<[u8]>]>, // the landing branch's CI workflows by file, as the forge holds them, the dispatched left out
    pub gates: Box<[Box<[u8]>]>,     // its test gates' names (landing by turn)
    pub tiers: Box<[Tier]>,
}

/// A role of the project's policy: its name, the reader's holding and its people count.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Role {
    pub number: u32,
    pub name: Box<[u8]>,
    pub yours: bool,
    pub holders: u32,
}

/// What an agent's card says of a charter, gathered by the root.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Agent {
    pub charter: u32,
    pub model: Option<Box<[u8]>>, // the model's shown name, else its name
    pub effort: Option<Box<[u8]>>,
    pub usable: bool,     // the reader's offer holds an account for it
    pub can: Box<[u8]>,   // `can(...)`'s words
    pub asked: Box<[u8]>, // `first_sentence(...)` of its instructions
}

/// Charter words for cards alone, read from the deployment and the tree being drawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CardCharters {
    pub deployment: Box<[CharterLine]>,
    pub project: Box<[CharterLine]>,
    pub gallery: Box<[CharterLine]>,
}

impl CardCharters {
    #[must_use]
    pub fn empty() -> Self {
        Self { deployment: Box::default(), project: Box::default(), gallery: Box::default() }
    }
}

/// A named charter's bounded line, kept apart from the words a run reads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CharterLine {
    pub name: Box<[u8]>,
    pub line: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inputs {
    pub branch: Box<[u8]>, // the landing branch, as `main`
    pub repository: Option<Repository>,
    pub rules: Box<[temper_engine_domain_forge_vocabulary::settings::Held]>, // every rule held for the project, items laid over
    pub sets: Box<[temper_protocol_reaches::PathSet]>,
    pub start: Start,
    pub producer: u32, // kind 3 number 1
    pub reviewer: u32, // kind 3 number 2
    pub by: temper_engine_domain_forge_change::Way,
    pub roles: Box<[Role]>,
    pub agents: Box<[Agent]>, // one per charter the path names
    pub card_charters: CardCharters,
}

/// How a way is offered through chat (temper/docs/design/domain/forge/change/branch-path.md, 2.1).
#[derive(Clone, Copy, Debug)]
pub struct Offer<'a> {
    pub delegate: bool,
    pub delivery_hook: bool,
    pub chat: Option<&'a Agent>,
    pub project_chat: Option<&'a temper_protocol_temper_dir::Recipe>,
}

/// Derive the branch's path (temper/docs/design/domain/forge/change/branch-path.md).
#[must_use]
pub fn derive(inputs: &Inputs) -> Path {
    draw(inputs, None)
}

/// Derive the same branch path, with the start as it is offered through chat.
#[must_use]
pub fn derive_offered(inputs: &Inputs, offer: Offer<'_>) -> Path {
    draw(inputs, Some(offer))
}

fn draw(inputs: &Inputs, offer: Option<Offer<'_>>) -> Path {
    let repository = match &inputs.repository {
        Some(repository) => {
            let mut name = skein_lib::List::uncapped();
            for part in [repository.owner.as_ref(), b"/", repository.name.as_ref()] {
                for &byte in part {
                    name.push(byte).expect("repository name fits memory");
                }
            }
            Some(name.into_boxed())
        }
        None => None,
    };
    let drawn = derive::stops(inputs, true, offer);
    Path { repository, branch: inputs.branch.clone(), stops: drawn.stops, gathered: drawn.gathered }
}

/// Count every stop the path would draw, including stops past the drawing bound.
#[must_use]
pub fn stop_count(inputs: &Inputs) -> usize {
    derive::stops(inputs, false, None).count
}

/// Count the offered path for judgement. The actor's card and exit kind do not add stops.
#[must_use]
pub fn offered_stop_count(inputs: &Inputs, delivery_hook: bool) -> usize {
    derive::stops(inputs, false, Some(Offer { delegate: false, delivery_hook, chat: None, project_chat: None })).count
}
