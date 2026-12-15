//! Application settings items, judgments and defaults (jig/docs/design/domain/connectors.md, 2; engine/vocabulary.md, 2.6).

use alloc::boxed::Box;
use skein_lib::Token;

mod catalogue;
mod charters;
mod projects;
pub mod rules;
pub use rules::Budgets;

pub use catalogue::{CatalogueModel, EFFORT_BYTES, EFFORTS, Model, ModelSource, Speed};
pub use charters::{Charter, CharterLater, CharterPart, HostKinds, Overlay, RunPolicy, parts_owned_bytes};
pub use projects::{ComposedCharter, ProjectCharter, ProjectCharters, RunNames, Template};

/// Jig's authority bits for the engine's tool families.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ToolFamilies {
    pub delegate: rules::Tools,
    pub message: rules::Tools,
    pub control: rules::Tools,
    pub decide: rules::Tools,
    pub propose: rules::Tools,
    pub subscribe: rules::Tools,
    pub effect: rules::Tools,
    pub note: rules::Tools,
    pub recall: rules::Tools,
    pub read: rules::Tools,
    pub settings: u64,
    /// An application's tools for a run that explains to its person (authority.md, 3).
    pub ask: rules::Tools,
}

impl ToolFamilies {
    /// Every offered family has one distinct authority bit.
    #[must_use]
    pub fn valid(&self) -> bool {
        let mut seen = 0_u64;
        for family in [
            self.delegate,
            self.message,
            self.control,
            self.decide,
            self.propose,
            self.subscribe,
            self.effect,
            self.note,
            self.recall,
            self.read,
            rules::Tools(self.settings),
            self.ask,
        ] {
            if family.0.count_ones() != 1 || seen & family.0 != 0 {
                return false;
            }
            seen |= family.0;
        }
        true
    }

    /// The twelve engine tool families, numbered alike in every deployment.
    pub const JIG: Self = Self {
        delegate: rules::Tools(1),
        message: rules::Tools(2),
        control: rules::Tools(4),
        decide: rules::Tools(8),
        propose: rules::Tools(16),
        subscribe: rules::Tools(32),
        effect: rules::Tools(64),
        note: rules::Tools(128),
        recall: rules::Tools(256),
        read: rules::Tools(512),
        settings: 1024,
        ask: rules::Tools(2048),
    };
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Follows {
    Default,
    Changed { revision: u32 },
    Removed { revision: u32 },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct State {
    pub follows: Follows,
    pub size: u32,
    pub charters: Box<[u32]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Override {
    pub name: Box<[u8]>,
    pub value: u64,
    pub reason: Box<[u8]>,
}

/// Whether the authenticated party is a person or a deployment service.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartyKind {
    /// A person authenticated by an application provider.
    Person,
    /// A service made by a project owner and authenticated by the deployment.
    Service,
}

/// A default a connector stored that the application no longer gives
/// (jig/docs/design/domain/engine/settings-application.md, 1; jig/docs/design/domain/connectors.md, section 17).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DroppedDefault {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
}

/// A connector's judgment of one item (jig/docs/design/domain/engine/settings-application.md, 1;
/// jig/docs/design/domain/connectors.md, section 17).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Judged {
    Accept { size: u32, charters: Box<[u32]> },
    Same,
    Refuse { why: Box<[u8]> },
}

/// A connector's default metadata (jig/docs/design/domain/engine/settings-application.md, 1;
/// jig/docs/design/domain/connectors.md, section 17).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DefaultState {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub size: u32,
    pub charters: Box<[u32]>,
    pub differs: bool,
}

/// An edit whose value stays with its connector (jig/docs/design/domain/engine/settings-application.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Edit {
    Set(Box<[u8]>),
    Remove,
    Reset,
}

/// One application setting handed to its connector (jig/docs/design/domain/engine/settings-application.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Item {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub edit: Edit,
}

/// An application item a restore proposes (jig/docs/design/domain/engine/settings.md, 10; jig/docs/design/domain/connectors.md, 17).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Restored {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub edit: RestoredEdit,
}

/// Where a restore takes an application's value (jig/docs/design/domain/engine/settings.md, 10; jig/docs/design/domain/connectors.md, 17).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RestoredEdit {
    Set { revision: u64 },
    Remove,
    Reset,
}

/// Facts owned by a settings handoff, taken within the decision
/// (jig/docs/design/domain/engine/peers.md, 5.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Facts {
    /// The revision the current values represent; the base revision for a judgement.
    pub against: u32,
    pub projects: Box<[Project]>,
    /// The rosters in scope. Scope zero includes the deployment and every project.
    pub rosters: Box<[Roster]>,
    /// Live tasks in scope, including unlabelled tasks an edit can name.
    pub tasks: Box<[Task]>,
    pub current: Values,
    /// The result of applying the jig edits, or `None` when the decision leaves these values alone.
    pub staged: Option<Box<Values>>,
    /// The connector's entries at judgement, or the committed entries for `Keep` and `Revision`.
    pub applications: Box<[Application]>,
}

impl Facts {
    /// A snapshot of a revision that offers only rules.
    #[must_use]
    pub fn rules_only(against: u32, rules: rules::Rules) -> Self {
        Self {
            against,
            current: Values {
                rules,
                templates: Box::default(),
                charters: Box::default(),
                catalogue: Box::default(),
                limits: Box::default(),
            },
            staged: None,
            projects: Box::default(),
            rosters: Box::default(),
            tasks: Box::default(),
            applications: Box::default(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Project {
    pub number: u32,
    pub name: Option<Box<str>>,
    pub open: bool,
    /// Merge these overrides with the deployment templates in `Facts::current`.
    pub template_overrides: Box<[crate::ops::party::TemplateOverride]>,
    /// Merge these, when present, in place of `template_overrides` in the staged view.
    pub staged_template_overrides: Option<Box<[crate::ops::party::TemplateOverride]>>,
    /// The newest kept set. Settings edits leave these independently kept sets unchanged.
    pub charter_set: Option<Box<ProjectCharters>>,
    /// Older sets still held by live work, in revision order.
    pub older_charter_sets: Box<[ProjectCharters]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Roster {
    pub scope: u32,
    pub members: Box<[Member]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Member {
    pub number: u64,
    pub kind: PartyKind,
    pub role: crate::ops::Role,
    /// The authenticated provider and stable subject, without display fields.
    pub identity: crate::lifecycle::IdentityKey,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Task {
    pub number: u64,
    pub project: u32,
    pub requester: crate::ops::Party,
    pub label: u32,
    pub phase: crate::ops::Phase,
    /// Names the executor charter for standing tasks.
    pub executor: crate::ops::Executor,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Values {
    pub templates: Box<[Template]>,
    pub charters: Box<[CharterFacts]>,
    pub catalogue: Box<[CatalogueModel]>,
    pub rules: rules::Rules,
    pub limits: Box<[Override]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterFacts {
    /// As assembled from settings, before resolving model names against the catalogue.
    pub made: Charter,
    /// The charter offered for new work, with catalogue choices resolved when available.
    pub offered: Option<Box<Charter>>,
    /// The retained or staged overlay itself, including the instructions and parts it adds.
    pub overlay: Option<Box<Overlay>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Application {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub follows: Follows,
}

/// What the engine asks of an application settings connector.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Judgement: judge items in order for the revision they would make, answered by `Up::Judged`.
    Judge {
        owner: Token,
        revision: u64,
        /// Accepted proposal whose kept values Set items name, with empty bytes.
        proposal: Option<u64>,
        items: Box<[Item]>,
        facts: Box<Facts>,
    },
    /// Judgement: judge restored values as proposal items, answered by `Up::Restored`.
    Restore { owner: Token, proposal: u64, items: Box<[Restored]>, facts: Box<Facts> },
    /// Notification: keep committed values, using a proposal's kept values when named; no answer.
    Keep { revision: u64, proposal: Option<u64>, items: Box<[Item]>, facts: Box<Facts> },
    /// Notification: current settings facts at the end of startup, with each committed
    /// revision and when a project is renamed.
    /// Carries deployment-wide facts, with only this connector's application entries; no answer.
    Revision { facts: Box<Facts> },
    /// Notification: keep a proposal's values, checked against the kinds' bounds alone; no answer.
    KeepProposal { proposal: u64, items: Box<[Item]> },
    /// Notification: erase a terminal proposal's values; no answer.
    DropProposal { proposal: u64 },
    /// Notification: erase replaced values below the history cutoff; no answer.
    ForgetReplaced { before: u64 },
    /// Notification: save the defaults, with no revision if none was needed; no answer.
    SaveDefaults { revision: Option<u64> },
}

/// A settings connector's judgements and defaults.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// At startup: a stored value of the connector's kinds it cannot hold.
    Unfit { kind: u32, scope: u32, number: u32 },
    /// The connector's judgement of the proposed items.
    Judged { owner: Token, judged: Box<[Judged]> },
    /// The connector's judgement of the restored items.
    Restored { owner: Token, judged: Box<[Judged]> },
    /// At startup: the connector's default states and those it no longer gives.
    Defaults { defaults: Box<[DefaultState]>, dropped: Box<[DroppedDefault]> },
}
