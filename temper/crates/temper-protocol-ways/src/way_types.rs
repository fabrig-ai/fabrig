//! The values of way files and resolved work texts (temper/docs/design/protocol/way-file.md, 2–7).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks::Reasons;
use temper_protocol_reaches::Classes;

pub type Name = Box<[u8]>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaysToml {
    pub offer: Box<[Name]>,
    pub default: Box<[(Command, Name)]>,
    pub defaults: Defaults,
    pub tasks: Box<[Recipe]>,
    pub chat: Recipe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Chat,
    Change,
    Goal,
    Milestone,
}

impl Command {
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Chat => b"chat",
            Self::Change => b"change",
            Self::Goal => b"goal",
            Self::Milestone => b"milestone",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defaults {
    pub landing_base: Landing,
    pub landing_held: Landing,
    pub gates_base: Option<Box<[Name]>>,
    pub gates_held: Option<Box<[Name]>>,
    pub reaches: Option<Classes>,
    pub questions: Option<Questions>,
    pub combine: Option<ProjectCombine>,
    pub sets: Box<[DefaultSet]>,
    pub rules: Box<[DefaultRule]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultSet {
    pub name: Name,
    pub patterns: Box<[Box<[u8]>]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRule {
    pub sets: Box<[Name]>,
    pub unless_only: Option<bool>,
    pub ci: Option<bool>,
    pub up_to_date: Option<bool>,
    pub gates: Option<Box<[Name]>>,
    pub approvals: Option<Box<[Approval]>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub ci: Option<bool>,
    pub up_to_date: Option<bool>,
    pub approvals: Option<Box<[Approval]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Approval {
    pub role: u32,
    pub people: u32,
    pub freshness: Freshness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Freshness {
    Exact,
    Clean,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Questions {
    Up,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub name: Name,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub start: Name,
    pub tasks: Box<[Recipe]>,
    pub reaches: Option<Classes>,
    pub takes: Box<[Take]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    Diff,
    Branch,
    Words,
    Documents,
}

impl Take {
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Diff => b"diff",
            Self::Branch => b"branch",
            Self::Words => b"words",
            Self::Documents => b"documents",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitKind {
    Landing,
    Delegate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exit {
    pub name: Name,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub kind: ExitKind,
    pub takes: Box<[Take]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Merge,
    Squash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectCombine {
    pub main: Combine,
    pub other: Combine,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub alone: bool,
    pub with: Option<Box<[Name]>>,
    pub at_most: Option<u16>,
    pub combine: Option<Combine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub name: Name,
    pub executor: Executor,
    pub contract: Option<ContractKind>,
    pub labels: Option<Box<[Name]>>,
    pub holds: Option<Holding>,
    pub conversation: Option<bool>,
    pub delegates: Option<Box<[Edge]>>,
    pub wakes: Option<Box<[Wake]>>,
    pub budget: Option<u64>,
    pub deadline: Option<u32>,
    pub priority: Option<u32>,
    pub tracked: Option<bool>,
    pub lens: Option<Box<[u8]>>,
    pub advisory: Option<bool>,
    pub freshness: Option<Freshness>,
    pub gathers: Option<Name>,
    pub into: Option<Into>,
    pub producer: Option<Producer>,
    pub gates: Option<Box<[Name]>>,
    pub landing: Landing,
    pub questions: Option<Questions>,
    pub share: Option<Share>,
    pub catch_up: Option<CatchUp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    None,
    Branch,
    Copy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Producer {
    Recipe(Name),
    Handed,
}

impl Recipe {
    /// Tracking after the recipe's omission rule, without changing its written value.
    pub(crate) fn is_tracked(&self) -> bool {
        self.tracked.unwrap_or(self.holds == Some(Holding::Branch))
    }
}

impl Landing {
    pub(crate) const EMPTY: Self = Self { ci: None, up_to_date: None, approvals: None };
}

impl Defaults {
    pub(crate) fn empty() -> Self {
        Self {
            landing_base: Landing::EMPTY,
            landing_held: Landing::EMPTY,
            gates_base: None,
            gates_held: None,
            reaches: None,
            questions: None,
            combine: None,
            sets: Box::default(),
            rules: Box::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Executor {
    Change,
    Gathering,
    Person,
    Agent { charter: AgentCharter, settings: Option<Name>, llm: Option<WayLlm> },
}

/// The agent recipe's model names as written, independent of a deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayLlm {
    pub model: Option<Box<[u8]>>,
    pub effort: Option<Box<[u8]>>,
    pub speed: Option<Box<[u8]>>,
    pub sub_agents: Box<[WayModel]>,
    pub later: Option<Box<WayLlm>>,
}

/// One sub-agent's named model and overrides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayModel {
    pub model: Box<[u8]>,
    pub effort: Option<Box<[u8]>>,
    pub speed: Option<Box<[u8]>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentCharter {
    Named(Name),
    Composed { instructions: Box<[Name]>, parts: Box<[ComposedPart]> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposedPart {
    pub on: Box<[Reasons]>,
    pub file: Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractKind {
    Report,
    Verdict,
    Change,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub recipe: Name,
    pub at_most: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    Results,
    Questions,
    News,
    Words,
    Timers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Into {
    Parent,
    Base,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUp {
    WhenNeeded,
    AfterEachLanding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StockWay {
    pub name: &'static [u8],
    pub text: &'static [u8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayChange {
    pub into: Into,
    pub producer: Option<GateCharter>,
    pub handed: bool,
    pub producer_llm: Option<WayLlm>,
    pub questions: Questions,
    pub landing: ResolvedLanding,
    pub gates: Box<[WayGate]>,
    pub rules: Box<[WayRule]>,
    pub priority: Option<u32>,
    pub share: Option<Share>,
    pub catch_up: CatchUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedLanding {
    pub ci: bool,
    pub up_to_date: bool,
    pub approvals: Box<[Approval]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayGate {
    pub from: GateFrom,
    pub name: Name,
    pub charter: GateCharter,
    pub path_only: bool,
    pub llm: Option<WayLlm>,
    pub advisory: bool,
    pub freshness: Freshness,
    pub lens: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateFrom {
    Way,
    Defaults,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateCharter {
    pub name: Name,
    pub scope: CharterScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharterScope {
    Project,
    Deployment,
    Composed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayRule {
    pub patterns: Box<[Box<[u8]>]>,
    pub unless_only: bool,
    pub ci: bool,
    pub up_to_date: bool,
    pub approvals: Box<[Approval]>,
    pub gates: Box<[Name]>,
}
