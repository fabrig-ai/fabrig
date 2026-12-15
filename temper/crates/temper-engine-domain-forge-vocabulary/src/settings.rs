//! Values and edits of the forge's kinds of settings
//! (temper/docs/design/protocol/configuration/settings-kinds.md, 1, and temper/docs/design/protocol/configuration/settings.md, 3;
//! temper/docs/design/domain/forge/change/gates.md, 3).
use alloc::boxed::Box;
#[expect(clippy::disallowed_types, reason = "the shared policy value carries the project numbers as a Vec")]
use alloc::vec::Vec;
use jig_domain_core_vocabulary::settings::{Override, OverrideFault, check_overrides};
mod limits;
pub use limits::{limits_from, limits_record};

use crate::{GatePattern, JudgeFreshness, Limits, Repository, Requires, Touched, gates::covers};

pub mod rule_checks;

#[expect(clippy::disallowed_types, reason = "the shared policy value carries the project numbers as a Vec")]
type ProjectNumbers = Vec<u32>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    DeploymentRules,
    ProjectRules,
    Charters,
    ProjectLanding,
    ProjectGates,
    ProjectQuestions,
    ProjectWays,
    ProjectClasses,
    /// A charter's words (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    CharterWords,
    /// A project's words (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    ProjectWords,
    /// A goal template's work (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    TemplateGoal,
    /// A project's follow (temper/docs/design/domain/forge/follows.md, 2).
    Follow,
    /// A project dependency (temper/docs/design/domain/forge/dependencies.md, 2).
    Dependency,
    ProjectAreas,
    ProjectTriager,
    Agents,
    Welcome,
    /// Deployment overrides (protocol/configuration/limit-settings.md, 2.3).
    Limits,
    ProjectStatusAgent,
    RunConfinement,
}

impl Kind {
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::DeploymentRules => 1,
            Self::ProjectRules => 2,
            Self::Charters => 3,
            Self::ProjectLanding => 4,
            Self::ProjectGates => 5,
            Self::ProjectQuestions => 6,
            Self::ProjectWays => 7,
            Self::ProjectClasses => 8,
            Self::CharterWords => 9,
            Self::ProjectWords => 10,
            Self::TemplateGoal => 11,
            Self::Follow => 12,
            Self::Dependency => 13,
            Self::ProjectAreas => 14,
            Self::ProjectTriager => 15,
            Self::Agents => 21,
            Self::Welcome => 20,
            Self::Limits => 22,
            Self::ProjectStatusAgent => 23,
            Self::RunConfinement => 24,
        }
    }

    #[must_use]
    pub const fn of(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::DeploymentRules),
            2 => Some(Self::ProjectRules),
            3 => Some(Self::Charters),
            4 => Some(Self::ProjectLanding),
            5 => Some(Self::ProjectGates),
            6 => Some(Self::ProjectQuestions),
            7 => Some(Self::ProjectWays),
            8 => Some(Self::ProjectClasses),
            9 => Some(Self::CharterWords),
            10 => Some(Self::ProjectWords),
            11 => Some(Self::TemplateGoal),
            12 => Some(Self::Follow),
            13 => Some(Self::Dependency),
            14 => Some(Self::ProjectAreas),
            15 => Some(Self::ProjectTriager),
            21 => Some(Self::Agents),
            20 => Some(Self::Welcome),
            22 => Some(Self::Limits),
            23 => Some(Self::ProjectStatusAgent),
            24 => Some(Self::RunConfinement),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the rule keeps each boolean from the settings record")]
pub struct LandingRule {
    pub pattern: GatePattern,
    pub enforce: bool,
    pub ci: bool,
    pub up_to_date: bool,
    pub gates: Box<[RuleGate]>,
    pub approvals: Box<[RuleApproval]>,
    pub sets: Box<[u8]>,
    pub pull_request: bool,
}

/// The stock's project rules 1 and 2 (temper/docs/design/protocol/configuration/stock-settings.md, 1).
#[must_use]
pub fn stock_project_rule() -> [LandingRule; 2] {
    [
        LandingRule {
            sets: Box::default(),
            pattern: GatePattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: crate::GateLast::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: true,
            up_to_date: true,
            pull_request: true,
            gates: Box::default(),
            approvals: Box::default(),
        },
        LandingRule {
            sets: Box::default(),
            pattern: GatePattern {
                segments: Box::new([b"branch".as_slice().into(), b"temper".as_slice().into()]),
                last: crate::GateLast::Open(Box::default()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            pull_request: false,
            gates: Box::default(),
            approvals: Box::default(),
        },
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RuleGate {
    pub number: u32,
    pub blocking: bool,
    pub freshness: JudgeFreshness,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RuleApproval {
    pub role: u32,
    pub people: u32,
    pub freshness: JudgeFreshness,
}

/// The deployment's welcome (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Welcome {
    pub shown: bool,
}

/// The project's status agent switch (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StatusAgent {
    pub on: bool,
}

/// A charter's line's byte bound (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
pub const LINE_BYTES: u32 = 120;

/// Project ownership (temper/docs/design/domain/areas.md, 2 and 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AreaOwner {
    Task(u64),
    Party(u64),
    Role(u32),
    Charter(u32),
    CharterNamed(Box<[u8]>),
}

impl AreaOwner {
    pub(crate) fn owned_bytes(&self) -> usize {
        match self {
            Self::CharterNamed(name) => name.len(),
            Self::Task(_) | Self::Party(_) | Self::Role(_) | Self::Charter(_) => 0,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Area {
    pub name: Box<[u8]>,
    pub words: Box<[u8]>,
    pub owner: AreaOwner,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectAreas {
    pub areas: Box<[Area]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectTriager {
    pub owner: AreaOwner,
}

/// Words saved with a setting fit `most`: 1 to `most` bytes of UTF-8 holding no
/// control character (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the forge judges whether setting words are UTF-8 at its boundary")]
pub fn words_fit(words: &[u8], most: u32) -> bool {
    if words.is_empty() || !within(words.len(), most) {
        return false;
    }
    let Ok(text) = core::str::from_utf8(words) else {
        return false;
    };
    for character in text.chars() {
        if character.is_control() {
            return false;
        }
    }
    true
}

/// A goal template's work, kind 11 (temper/docs/design/protocol/configuration/settings-kinds.md, 1):
/// whether its coordinator designs first and makes a close-out; neither with none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TemplateGoal {
    pub design: bool,
    pub close_out: bool,
}

/// A project's follow, kind 12 (temper/docs/design/domain/forge/follows.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Follow {
    pub source: FollowSource,
    pub target: FollowTarget,
    pub owner: FollowOwner,
    pub start: FollowStart,
    pub way: Option<Box<[u8]>>,
    pub check: FollowCheck,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowSource {
    pub repository: skein_forge::api::Repository,
    pub branch: Box<[u8]>,
    pub paths: Box<[Box<[u8]>]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowTarget {
    pub repository: skein_forge::api::Repository,
    pub branch: Box<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FollowOwner {
    Person(u64),
    Task(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FollowStart {
    Owner,
    Code,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowCheck {
    pub workflow: Box<[u8]>,
    pub artifact: Box<[u8]>,
    pub format: temper_engine_domain_forge_tiers::Format,
}

#[path = "settings/follow.rs"]
mod follow;
pub use follow::{follow_from, follow_record};

/// A dependency on another project (temper/docs/design/domain/forge/dependencies.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Dependency {
    pub project: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Value {
    /// Retired; kept empty for stored rows.
    Landing,
    /// Retired; kept empty for stored rows.
    Gates,
    Welcome(Welcome),
    StatusAgent(StatusAgent),
    RunConfinement(ProjectNumbers),
    Limits(Box<[Override]>),
    Rule(LandingRule),
    Charter(u32),
    /// Retired; kept empty for stored rows.
    Questions,
    /// An empty, retired setting retained for stored rows.
    Ways,
    Classes(temper_protocol_reaches::Classes),
    /// A charter's line (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    CharterWords(Box<[u8]>),
    /// A project's headline and lede (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    /// An empty, retired setting retained for stored rows.
    ProjectWords,
    /// A goal template's work (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    Goal(TemplateGoal),
    Follow(Follow),
    Dependency(Dependency),
    ProjectAreas(ProjectAreas),
    ProjectTriager(ProjectTriager),
    AgentFigures(AgentFigures),
}

/// A value and the bytes of its encoding counted by jig, measured where it
/// was decoded or made (temper/docs/design/domain/routing.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SizedValue {
    pub value: Value,
    pub size: u32,
}

/// The stock gives no values to individual projects
/// (temper/docs/design/protocol/configuration/stock-settings.md, 1).
#[must_use]
pub const fn project_stock(_kind: u32) -> Option<SizedValue> {
    None
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Edit {
    Set(SizedValue),
    Remove,
    Reset,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asked {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub edit: Edit,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Judged {
    Accept { size: u32, charter: Option<u32> },
    Same,
    Refuse(Refusal),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Stock {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub value: SizedValue,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DefaultState {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub size: u32,
    pub charter: Option<u32>,
    pub differs: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ForgeCharters {
    pub change: u32,
    pub review: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SettingSlot {
    Default,
    Change,
    Proposal(u64),
    Replaced(u64),
}

/// The store's key order (temper/docs/design/protocol/store.md, sections 2 and 3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SettingKey {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub slot: SettingSlot,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SettingRow {
    pub key: SettingKey,
    pub edit: Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub role_budget: u64,
    pub landing_members: u32,
    pub rerun_processes: u32,
    pub repositories: u32,
    pub landing_gates: u32,
    pub tiers: u32,
    pub ignored_paths: u32,
    pub landing_rules: u32,
    pub gates: u32,
    pub roles: u32,
    pub segments: u32,
    pub segment_bytes: u32,
    pub follows: u32,
    pub dependencies: u32,
    pub follow_paths: u32,
    pub name_bytes: u32,
}

impl Bounds {
    /// Deployment figures for setting values and the project's `.temper/` files.
    #[must_use]
    pub fn from_forge(limits: &Limits) -> Self {
        Self {
            role_budget: limits.role_budget,
            landing_members: limits.landing_members,
            rerun_processes: limits.rerun_processes,
            repositories: limits.repositories,
            landing_gates: limits.gates,
            tiers: limits.tiers.tiers,
            ignored_paths: limits.ignored_paths,
            landing_rules: limits.landing_rules,
            gates: limits.change_policy.gates,
            roles: limits.roles,
            segments: limits.authority_segments,
            segment_bytes: limits.authority_segment_bytes.min(limits.name_bytes),
            follows: limits.follows,
            dependencies: limits.dependencies,
            follow_paths: limits.follow_paths,
            name_bytes: limits.name_bytes,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub value: Option<Value>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    Landing {
        field: &'static [u8],
        rule: &'static [u8],
    },
    Kind,
    Scope,
    Number,
    Pattern,
    Gates,
    Approvals,
    RuleSets,
    Charter,
    Value,
    ConfinementRemove,
    ConfinementProjects,
    Replaced,
    Retired,
    RetiredProjectLanding,
    RetiredProjectGates,
    QuestionsAlwaysUp,
    RetiredWays,
    RetiredProjectWords,
    RetiredClasses,
    /// Invalid setting words (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    Words,
    Overrides(OverrideFault),
    FollowPaths,
    FollowPath,
    FollowWay,
    FollowCheck,
    FollowBranch,
    FollowFixed,
    Owner {
        name: Box<[u8]>,
        owner: AreaOwner,
    },
    Agent {
        name: Box<[u8]>,
        rule: &'static [u8],
    },
    Area {
        name: Box<[u8]>,
        rule: &'static [u8],
    },
}

fn owner_refusal_words(name: &[u8], kind: &[u8], owner: &[u8]) -> Box<[u8]> {
    let mut words = skein_lib::List::uncapped();
    for part in [name, b": owner ", kind, b" ", owner, b" is not of the project"] {
        for &byte in part {
            words.push(byte).expect("bounded owner refusal");
        }
    }
    words.into_boxed()
}

impl Refusal {
    #[must_use]
    pub fn words(&self) -> Box<[u8]> {
        if let Self::Landing { field, rule } = self {
            let mut words = skein_lib::List::uncapped();
            for part in [*field, b": ", *rule] {
                for &byte in part {
                    words.push(byte).expect("bounded landing refusal");
                }
            }
            return words.into_boxed();
        }
        if let Self::Owner { name, owner } = self {
            let (kind, number) = match owner {
                AreaOwner::Task(n) => (b"task".as_slice(), *n),
                AreaOwner::Party(n) => (b"party".as_slice(), *n),
                AreaOwner::Role(n) => (b"role".as_slice(), u64::from(*n)),
                AreaOwner::Charter(n) => (b"charter".as_slice(), u64::from(*n)),
                AreaOwner::CharterNamed(charter) => return owner_refusal_words(name, b"charter", charter),
            };
            return owner_refusal_words(name, kind, skein_lib::Decimal::of(number).as_bytes());
        }
        if let Self::Area { name, rule } | Self::Agent { name, rule } = self {
            let mut words = skein_lib::List::uncapped();
            let prefix = if let Self::Agent { .. } = self { b"agents ".as_slice() } else { b"area ".as_slice() };
            for part in [prefix, name, b": ", rule] {
                for &byte in part {
                    words.push(byte).expect("bounded area refusal");
                }
            }
            return words.into_boxed();
        }
        let words: &[u8] = match self {
            Self::Overrides(fault) => return limits::fault_words(*fault),
            Self::Kind => b"not a kind of the forge's",
            Self::Scope => b"a scope this kind does not have",
            Self::Number => b"a number this kind does not have",
            Self::Pattern => b"a pattern that is not a landing branch's, or past the pattern bounds",
            Self::Gates => b"more gates than forge.change_policy.gates, or a gate twice",
            Self::Approvals => b"an approval of no people, a role twice, or one past authority.roles",
            Self::RuleSets => b"a landing rule names no path set: rules by path are written in .temper/ways.toml",
            Self::Charter => b"a charter outside 1 to 64, or the forge's charter removed",
            Self::Value => b"a value of another kind",
            Self::ConfinementRemove => b"run-confinement cannot be removed; reset it to the empty default",
            Self::ConfinementProjects => b"run-confinement takes at most 256 distinct nonzero project numbers",
            Self::Retired => b"retired stored setting",
            Self::Replaced => b"the replaced value is no longer kept",
            Self::FollowPaths => b"more paths than forge.follow_paths",
            Self::FollowPath => b"a malformed path or one past 256 bytes",
            Self::FollowWay => b"its way must name a way in 1 to 32 bytes",
            Self::FollowCheck => b"a check with an empty member or one past 256 bytes",
            Self::FollowBranch => b"a branch past forge.name_bytes",
            Self::FollowFixed => b"its source and target are fixed; remove it and add another",
            Self::Words => b"words that are empty, past their bound, not UTF-8 or holding a control character",
            Self::RetiredProjectLanding => b"a project's landing is in .temper/landing.toml: change it by a landing",
            Self::RetiredProjectGates => b"gates and tiers are in each repository's .temper/ci.toml",
            Self::QuestionsAlwaysUp => b"questions always go up",
            Self::RetiredWays => b"kind 7, a project's ways, is retired: a project's ways are its .temper/ways files",
            Self::RetiredProjectWords => b"kind 10, a project's words, is retired",
            Self::Landing { .. } | Self::Agent { .. } | Self::Area { .. } | Self::Owner { .. } => {
                unreachable!("area refusal rendered above")
            }
            Self::RetiredClasses => {
                b"kind 8, a project's classes, is retired: what reaches a person is written in .temper/ways.toml"
            }
        };
        words.into()
    }
}

/// A set of this kind is refused both at acceptance and in the asking tool.
#[must_use]
pub const fn retired_refusal(number: u32) -> Option<Refusal> {
    match number {
        2 | 4 => Some(Refusal::RetiredProjectLanding),
        5 => Some(Refusal::RetiredProjectGates),
        6 => Some(Refusal::QuestionsAlwaysUp),
        7 => Some(Refusal::RetiredWays),
        8 => Some(Refusal::RetiredClasses),
        10 => Some(Refusal::RetiredProjectWords),
        _ => None,
    }
}

fn within(len: usize, bound: u32) -> bool {
    match u32::try_from(len) {
        Ok(len) => len <= bound,
        Err(_) => false,
    }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive judgement keeps each setting kind and its refusals together")]
pub fn judge(item: &Item, bounds: &Bounds) -> Result<(), Refusal> {
    let kind = Kind::of(item.kind).ok_or(Refusal::Kind)?;
    match kind {
        Kind::DeploymentRules
        | Kind::Charters
        | Kind::CharterWords
        | Kind::TemplateGoal
        | Kind::Agents
        | Kind::Welcome
        | Kind::RunConfinement
        | Kind::Limits
            if item.scope != 0 =>
        {
            return Err(Refusal::Scope);
        }
        Kind::ProjectRules
        | Kind::ProjectLanding
        | Kind::ProjectGates
        | Kind::ProjectQuestions
        | Kind::ProjectWays
        | Kind::ProjectClasses
        | Kind::ProjectAreas
        | Kind::ProjectTriager
        | Kind::ProjectStatusAgent
        | Kind::ProjectWords
        | Kind::Dependency
        | Kind::Follow
            if item.scope == 0 =>
        {
            return Err(Refusal::Scope);
        }
        Kind::DeploymentRules
        | Kind::ProjectRules
        | Kind::Charters
        | Kind::ProjectLanding
        | Kind::ProjectGates
        | Kind::ProjectQuestions
        | Kind::ProjectWays
        | Kind::ProjectClasses
        | Kind::CharterWords
        | Kind::ProjectWords
        | Kind::TemplateGoal
        | Kind::ProjectAreas
        | Kind::ProjectTriager
        | Kind::ProjectStatusAgent
        | Kind::Dependency
        | Kind::Follow
        | Kind::RunConfinement
        | Kind::Limits
        | Kind::Agents
        | Kind::Welcome => {}
    }
    let numbers = match kind {
        Kind::DeploymentRules | Kind::ProjectRules => bounds.landing_rules,
        Kind::Charters => 2,
        Kind::CharterWords | Kind::TemplateGoal => jig_domain_core_vocabulary::people::NUMBERS,
        Kind::ProjectLanding
        | Kind::ProjectGates
        | Kind::ProjectQuestions
        | Kind::ProjectWays
        | Kind::ProjectClasses
        | Kind::ProjectAreas
        | Kind::ProjectTriager
        | Kind::ProjectStatusAgent
        | Kind::ProjectWords
        | Kind::RunConfinement
        | Kind::Limits
        | Kind::Agents
        | Kind::Welcome => 1,
        Kind::Follow => bounds.follows,
        Kind::Dependency => bounds.dependencies,
    };
    if item.number == 0 || item.number > numbers {
        return Err(Refusal::Number);
    }
    if let Some(refusal) = retired_refusal(item.kind) {
        return if item.value.is_some() { Err(refusal) } else { Ok(()) };
    }
    let rule = match kind {
        Kind::Limits => {
            return match &item.value {
                Some(Value::Limits(value)) => match check_overrides(value) {
                    Ok(()) => Ok(()),
                    Err(fault) => Err(Refusal::Overrides(fault)),
                },
                None => Ok(()),
                Some(
                    Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::ProjectAreas(_)
                    | Value::ProjectTriager(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::DeploymentRules => match &item.value {
            Some(Value::Rule(rule)) => rule,
            Some(
                Value::Dependency(_)
                | Value::Follow(_)
                | Value::Charter(_)
                | Value::Goal(_)
                | Value::Questions
                | Value::Ways
                | Value::Limits(_)
                | Value::CharterWords(_)
                | Value::Classes(_)
                | Value::ProjectAreas(_)
                | Value::AgentFigures(_)
                | Value::Landing
                | Value::Gates
                | Value::RunConfinement(_)
                | Value::StatusAgent(_)
                | Value::Welcome(_)
                | Value::ProjectTriager(_)
                | Value::ProjectWords,
            ) => return Err(Refusal::Value),
            None => return Ok(()),
        },
        Kind::Charters => {
            return match &item.value {
                Some(Value::Charter(charter))
                    if *charter > 0 && *charter <= jig_domain_core_vocabulary::people::NUMBERS =>
                {
                    Ok(())
                }
                Some(Value::Charter(_)) | None => Err(Refusal::Charter),
                Some(
                    Value::Dependency(_)
                    | Value::Follow(_)
                    | Value::Rule(_)
                    | Value::Goal(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::Classes(_)
                    | Value::ProjectAreas(_)
                    | Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_)
                    | Value::ProjectWords,
                ) => Err(Refusal::Value),
            };
        }
        Kind::ProjectRules
        | Kind::ProjectLanding
        | Kind::ProjectGates
        | Kind::ProjectQuestions
        | Kind::ProjectClasses
        | Kind::ProjectWays
        | Kind::ProjectWords => unreachable!("retired kinds judged above"),
        Kind::CharterWords => {
            return match &item.value {
                Some(Value::CharterWords(line)) => {
                    if words_fit(line, LINE_BYTES) {
                        Ok(())
                    } else {
                        Err(Refusal::Words)
                    }
                }
                None => Ok(()),
                Some(
                    Value::Limits(_)
                    | Value::Dependency(_)
                    | Value::Follow(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Goal(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::ProjectAreas(_)
                    | Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_)
                    | Value::ProjectWords,
                ) => Err(Refusal::Value),
            };
        }
        Kind::ProjectAreas => {
            return match &item.value {
                Some(Value::ProjectAreas(value)) => judge_areas(value),
                None => Ok(()),
                Some(
                    Value::AgentFigures(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Goal(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::Agents => {
            return match &item.value {
                Some(Value::AgentFigures(value)) => agents::judge(value),
                None => Ok(()),
                Some(
                    Value::Limits(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::ProjectAreas(_)
                    | Value::ProjectTriager(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::ProjectTriager => {
            return match &item.value {
                Some(Value::ProjectTriager(_)) | None => Ok(()),
                Some(
                    Value::AgentFigures(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Goal(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Landing
                    | Value::Gates
                    | Value::ProjectAreas(_)
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::Dependency => {
            return match &item.value {
                Some(Value::Dependency(value)) if value.project != 0 => Ok(()),
                None => Ok(()),
                Some(
                    Value::ProjectAreas(_)
                    | Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_)
                    | Value::Dependency(_)
                    | Value::Follow(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::Follow => {
            return match &item.value {
                Some(Value::Follow(value)) => follow::judge(value, bounds),
                None => Ok(()),
                Some(
                    Value::ProjectAreas(_)
                    | Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_)
                    | Value::Dependency(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::Welcome => {
            return match &item.value {
                Some(Value::Welcome(_)) | None => Ok(()),
                Some(
                    Value::AgentFigures(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::ProjectAreas(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::ProjectTriager(_)
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::ProjectStatusAgent => {
            return match &item.value {
                Some(Value::StatusAgent(_)) | None => Ok(()),
                Some(
                    Value::AgentFigures(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::ProjectAreas(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::ProjectTriager(_)
                    | Value::Welcome(_)
                    | Value::RunConfinement(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::RunConfinement => {
            return match &item.value {
                Some(Value::RunConfinement(projects)) => check_run_confinement(projects),
                None => Err(Refusal::ConfinementRemove),
                Some(
                    Value::AgentFigures(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Classes(_)
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::ProjectWords
                    | Value::Goal(_)
                    | Value::Follow(_)
                    | Value::Dependency(_)
                    | Value::ProjectAreas(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::ProjectTriager(_)
                    | Value::Welcome(_)
                    | Value::StatusAgent(_),
                ) => Err(Refusal::Value),
            };
        }
        Kind::TemplateGoal => {
            return match &item.value {
                Some(Value::Goal(_)) | None => Ok(()),
                Some(
                    Value::Dependency(_)
                    | Value::Follow(_)
                    | Value::Rule(_)
                    | Value::Charter(_)
                    | Value::Questions
                    | Value::Ways
                    | Value::Limits(_)
                    | Value::CharterWords(_)
                    | Value::Classes(_)
                    | Value::ProjectAreas(_)
                    | Value::AgentFigures(_)
                    | Value::Landing
                    | Value::Gates
                    | Value::RunConfinement(_)
                    | Value::StatusAgent(_)
                    | Value::Welcome(_)
                    | Value::ProjectTriager(_)
                    | Value::ProjectWords,
                ) => Err(Refusal::Value),
            };
        }
    };
    if rule_checks::pattern(&rule.pattern, bounds, kind == Kind::ProjectRules).is_some() {
        return Err(Refusal::Pattern);
    }
    if rule_checks::gates(&rule.gates, bounds).is_some() {
        return Err(Refusal::Gates);
    }
    if rule_checks::approvals(&rule.approvals, bounds).is_some() {
        return Err(Refusal::Approvals);
    }
    if !rule.pull_request && rule.ci {
        return Err(Refusal::Landing { field: b"`ci`", rule: rule_checks::CI_WITHOUT_PULL_REQUEST });
    }
    if !rule.pull_request && rule.up_to_date {
        return Err(Refusal::Landing { field: b"`up_to_date`", rule: rule_checks::UPDATE_WITHOUT_PULL_REQUEST });
    }
    if !rule.sets.is_empty() {
        return Err(Refusal::RuleSets);
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Held {
    pub scope: u32,
    pub number: u32,
    pub rule: LandingRule,
}

impl Held {
    #[must_use]
    pub fn stock_project(scope: u32) -> [Self; 2] {
        let [main, goal] = stock_project_rule();
        [Self { scope, number: 1, rule: main }, Self { scope, number: 2, rule: goal }]
    }
}

/// Current rules by scope (temper/docs/design/domain/forge/change/gates.md, 3).
#[derive(Hash, Debug)]
pub struct HeldRules {
    pub deployment: Box<[Held]>,
    pub every_project: Box<[Held]>,
    pub projects: skein_lib::Map<u32, Box<[Held]>>,
    /// A home's rules replace the whole project scope, including the stock's rules.
    pub file_projects: skein_lib::Map<u32, Box<[Held]>>,
}

/// The procedure's waits over the supplied scopes' rules, enforcing or not
/// (temper/docs/design/domain/forge/change/gates.md, 2).
#[must_use]
pub fn requires(held: &[Held], repository: &Repository, branch: &[u8], touched: Touched) -> Requires {
    let mut result = Requires { ci: false, up_to_date: false, pull_request: false };
    let mut covered = false;
    for held in held {
        if covers(&held.rule, repository, branch, touched) {
            covered = true;
            result.ci |= held.rule.ci;
            result.up_to_date |= held.rule.up_to_date;
            result.pull_request |= held.rule.pull_request;
        }
    }
    if covered { result } else { Requires { ci: true, up_to_date: true, pull_request: true } }
}

/// Defaults, changes, proposals and replaced values (jig/docs/design/domain/connectors.md, 17).
#[must_use]
pub fn rows(l: &Limits) -> Option<u32> {
    let rules = l.judge_projects.checked_add(1)?.checked_mul(l.landing_rules)?;
    let values = rules
        // Two forge charters, welcome, agent figures, and run confinement.
        .checked_add(5)?
        .checked_add(l.judge_projects.checked_mul(2)?)?
        // Project landing and project gates, kinds 4 and 5.
        .checked_add(l.judge_projects.checked_mul(2)?)?
        .checked_add(l.judge_projects.checked_mul(l.follows)?)?
        .checked_add(l.judge_projects.checked_mul(l.dependencies)?)?;
    values.checked_mul(2)?.checked_add(l.setting_proposals.checked_add(l.setting_history)?.checked_mul(values)?)
}

/// Maximum number of projects in the deployment’s run-confinement list.
pub const RUN_CONFINEMENT_PROJECTS: usize = 256;

pub fn check_run_confinement(projects: &[u32]) -> Result<(), Refusal> {
    if projects.len() > RUN_CONFINEMENT_PROJECTS {
        return Err(Refusal::ConfinementProjects);
    }
    let mut seen = skein_lib::Set::with_capacity(u32::try_from(projects.len()).expect("bounded project count"));
    for &project in projects {
        if project == 0 || !seen.insert(project).expect("bounded project count") {
            return Err(Refusal::ConfinementProjects);
        }
    }
    Ok(())
}

fn judge_areas(value: &ProjectAreas) -> Result<(), Refusal> {
    if !within(value.areas.len(), 16) {
        return Err(Refusal::Area {
            name: value.areas.get(16).expect("past 16 areas").name.clone(),
            rule: b"more than 16 areas",
        });
    }
    for (at, area) in value.areas.iter().enumerate() {
        let mut twice = false;
        for prior in value.areas.iter().take(at) {
            twice |= prior.name == area.name;
        }
        let rule: &'static [u8] = if !area_name_fits(&area.name) {
            b"name must be 1 to 32 bytes of lowercase ASCII letters, digits and -, starting with a letter"
        } else if !words_fit(&area.words, 480) {
            b"words must be 1 to 480 bytes of UTF-8 with no control character"
        } else if twice {
            b"name occurs twice"
        } else {
            continue;
        };
        return Err(Refusal::Area { name: area.name.clone(), rule });
    }
    Ok(())
}
fn area_name_fits(name: &[u8]) -> bool {
    let Some(first) = name.first() else { return false };
    if !first.is_ascii_lowercase() || !within(name.len(), 32) {
        return false;
    }
    for byte in name {
        if !byte.is_ascii_lowercase() && !byte.is_ascii_digit() && *byte != b'-' {
            return false;
        }
    }
    true
}

/// Name a retired stored setting in ctl's terms (protocol/configuration/settings-kinds.md, 1).
#[must_use]
pub fn retired_words(key: SettingKey) -> Box<[u8]> {
    let (name, number) = if key.kind == 6 {
        (b"project-questions ".as_slice(), key.scope)
    } else {
        (b"forge-charter ".as_slice(), key.number)
    };
    let number = skein_lib::Decimal::of(u64::from(number));
    let reason = b": retired stored setting";
    let length = name
        .len()
        .checked_add(number.as_bytes().len())
        .expect("bounded setting identity")
        .checked_add(reason.len())
        .expect("bounded refusal");
    let mut words = skein_lib::Writer::new(length);
    words.put(name).expect("sized setting name");
    words.put(number.as_bytes()).expect("sized setting number");
    words.put(reason).expect("sized refusal");
    words.finish()
}

/// Typed agents figures use the client's bounded records directly
/// (temper/docs/design/protocol/configuration/figures.md, 5).
pub use temper_client_protocol_wire::v1::{AgentEndpointLimits, AgentFigure, AgentFigures, AgentLimits, Oversized};
#[path = "settings/agents.rs"]
pub mod agents;
pub(crate) mod landing;
mod repairs;
pub use landing::{
    CARRIER, COPY_IDLE_ASK_SECONDS_DEFAULT, COPY_IDLE_SECONDS, Flakes, GATE_TIMEOUT_MS, LIVE_COPIES_PER_PERSON_DEFAULT,
    LandingWait, LandingWay, ProjectLanding, RepositoryGateBounds, SIGN_OFF_DEFAULT, judge_batch, judge_gate_timeout,
    judge_reruns, repair_wait_fault,
};
pub use repairs::{REPAIR_ATTEMPTS, REPAIR_DEADLINE_MS, REPAIR_GOALS, RepairSettings, Repairs};
