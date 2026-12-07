//! The signed-in party document (client/domain/contract/documents.md, 1).
use super::{
    Beyond, Count, DocumentText, HeldRole, Needs, PartyKind, PoolLedger, TaskContractDocument, TaskFlags,
    TemplateBudget, TemplateDeadline, TemplateExecutor,
};
use alloc::boxed::Box;
use skein_lib::{Duration, List, Wall};
/// Whether the deployment judges spend against its budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Budgets {
    On,
    Off,
}

/// Who is signed in and what the engine offers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Me {
    pub budgets: Budgets,
    pub party: MeParty,
    pub projects: List<MeProject>,
    /// Offered charters with names, in number order.
    pub charters: List<MeCharter>,
    pub needs: Needs,
    pub needs_total: u32,
    pub updates: Count,
    pub results_seen: u64,
    pub cut: bool,
    pub retention: Duration,
    pub deployment_role: Option<HeldRole>,
    /// Public configured provider offers within the document line bound.
    pub providers: List<super::ProviderOffer>,
    /// Whether additional provider offers were omitted.
    pub providers_cut: bool,
    /// Actual startup key ceiling, including the client carried-value bound.
    pub key_bytes: u32,
    /// The driver's redirect bound: the most bytes a pasted sign-in address may have.
    pub redirect_bytes: u32,
    /// The most bytes a party's words may have: a task's spec, a message, an answer.
    pub words_bytes: u32,
    /// When the sign-in reading this document expires.
    pub sign_in_expires: Wall,
}

/// The authenticated identity, with independently supplied local text loss.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeParty {
    pub number: u64,
    pub kind: PartyKind,
    pub login: DocumentText,
    pub name: DocumentText,
}

/// A named charter offered by the settings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeCharter {
    pub number: u32,
    pub name: Box<[u8]>,
}

/// Project membership, retained pool and public identifier (jig/docs/design/client/domain/contract/documents.md, 1; jig/docs/design/domain/people/public-reading.md, 8).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeProject {
    pub left_out: u32,
    pub project: u32,
    pub name: DocumentText,
    pub role: HeldRole,
    pub pool: Option<PoolLedger>,
    pub templates: List<Template>,
    pub creating: Option<Creating>,
    /// The models the party may choose here, as its authority allows them, in configuration's order.
    pub models: List<super::MeModel>,
    pub defaults: List<MeDefault>,
    /// Its public identifier while public, none while private.
    pub public: Option<u64>,
    /// A mark of the project's members and their roles.
    pub members: u64,
}

/// One actual procedure alternative supplied for the fixed goal form.
/// See domain/people/acts.md, 1, and client/domain/contract/requests.md, 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreateProcedure {
    pub connector: u16,
    pub code: u32,
}

/// The first creating bound and the project ceiling (client/domain/contract/documents.md, 3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CreateBounds {
    pub authority: Box<super::AuthorityDocument>,
    pub pool_left: u64,
    pub charters: List<u32>,
    pub procedures: List<CreateProcedure>,
    pub latest: Option<Wall>,
    pub budget: u64,
    pub maximum_budget: u64,
    pub maximum_deadline: Option<Wall>,
}
/// Creating's first bound and what happens beyond it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Creating {
    pub within: CreateBounds,
    pub beyond: Beyond,
}
/// A configured template merged with its project's overrides (protocol/configuration-templates.md, 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Template {
    pub name: Option<Box<[u8]>>,
    pub resources: List<super::Symbol>,
    pub number: u32,
    pub shown: DocumentText,
    pub executor: TemplateExecutor,
    pub contract: TaskContractDocument,
    pub shallower: u32,
    pub budget: TemplateBudget,
    pub deadline: TemplateDeadline,
    pub tracked: Option<u32>,
    pub flags: TaskFlags,
    pub label: u32,
    pub grace: Option<Duration>,
    /// The LLM choice the template gives its task; `None` is its charter's default.
    pub llm: Option<super::LlmChoice>,
    pub cadence: Option<super::Cadence>,
}

/// A template's preview, separate from its configured LLM intent (client/domain/contract/documents.md, 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeDefault {
    pub template: u32,
    pub choice: super::LlmChoice,
}
