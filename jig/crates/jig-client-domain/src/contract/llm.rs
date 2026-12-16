//! A task's LLM choice and the models a party may choose, named as configuration names them
//! (client/domain/contract/requests.md, 2, and client/domain/contract/documents.md, 1; domain/tasks/README.md, 3). The engine maps the names.
use super::Text;
use alloc::boxed::Box;
use skein_lib::List;

/// One model, its effort and its speed, each by its configured name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelEffort {
    pub model: Text,
    /// One of the efforts the model declares; `None` is its LLM provider's default.
    pub effort: Option<Text>,
    /// By name, `standard`, or `None` (domain/tasks/README.md, 3).
    pub speed: Option<Text>,
}

/// The choice for runs after the first activation
/// (jig/docs/design/client/domain/contract/documents.md, 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LlmLater {
    pub main: Option<ModelEffort>,
    /// `None` leaves this member to the charter; an empty list names none.
    pub subagents: Option<List<ModelEffort>>,
}
/// What an agent task's runs' LLMs are: its main model and those its sub-agents may use
/// (jig/docs/design/client/domain/contract/documents.md, 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LlmChoice {
    /// Creator preference, separate from the task's last successfully claimed account.
    pub account: Option<u32>,
    pub main: Option<ModelEffort>,
    /// `None` leaves this member to the charter; an empty list names none.
    pub subagents: Option<List<ModelEffort>>,
    pub later: Option<LlmLater>,
}

/// Which shown members of the task's resolved LLM choice came from its charter
/// (jig/docs/design/client/domain/contract/documents.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools, reason = "each shown LLM member has independent charter provenance")]
pub struct CharterGave {
    pub main: bool,
    pub subagents: bool,
    pub later_main: bool,
    pub later_subagents: bool,
}

/// A model the party may choose in a project, with what configuration gives it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeModel {
    pub new_until: Option<skein_lib::Wall>,
    pub number: u32,
    pub source: super::ModelSource,
    pub estimated: bool,
    pub name: Text,
    /// The LLM provider that serves it, when configuration names one.
    pub provider: Option<u32>,
    /// Its context window in tokens.
    pub window: u32,
    /// Its longest completion in tokens.
    pub output: u32,
    /// The efforts it declares, in its order.
    pub efforts: List<Text>,
    /// The default among its efforts; none only when it declares none.
    pub effort: Option<Text>,
    /// Its configured prices.
    pub prices: ModelPrices,
    /// What it is good at, as configured, if given.
    pub description: Option<Text>,
    /// Its configured name for showing.
    pub shown: Option<Text>,
    /// Accounts that can run it, in selection order.
    pub accounts: List<u32>,
    pub picker: bool,
    /// The faster speeds it is served at, in the model's order (settings-catalogue.md, 1).
    pub speeds: List<super::SettingSpeed>,
    /// Its default speed by name; `None` for the provider's standard.
    pub speed: Option<Text>,
}

/// Amounts per `unit` tokens in the deployment's spend unit. Without a separate cache-write
/// price, cache writes are priced at input (client/domain/contract/documents.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelPrices {
    pub input: u64,
    pub cached: u64,
    pub cache_write: Option<u64>,
    pub output: u64,
    pub unit: u32,
}

/// Why a named model was refused (domain/tasks/README.md, 4 and domain/tasks/changes.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LlmWhy {
    /// The model is not configured.
    Unconfigured,
    /// The effort is not one the model declares, or none is named for a model that declares some.
    Effort,
    /// The model is not one of the task's charter's.
    Charter,
    /// The task's authority does not allow the model.
    Authority,
    /// The task's executor runs no model.
    Procedure,
    /// The sub-agents name the model twice.
    Repeated,
    /// The speed is not one the model declares, nor `standard`.
    Speed,
}

/// Why an explicit account cannot fund the prospective task (domain/accounts-uses.md, 1.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccountWhy {
    Unknown,
    Provider,
    Uses,
    Limited,
}

/// The task's current next-run wait. Deadlines are wall times; None is unknown, never zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskRunWait {
    Account { account: Option<u32>, source: Option<u32>, why: TaskWaitWhy },
    Credential,
    Host,
    Refused(TaskWaitRefused),
    Worker { worker: u32, until: skein_lib::Wall },
}
/// The engine's current refusal explanation (client/domain/contract/documents.md, 1).
/// Hello is an observed volatile fleet fact, kept only in the current document.
/// It does not change task phase.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskWaitRefused {
    Hello { kind: super::HostKind, at: skein_lib::Wall, why: super::HelloRefusal, figures: Option<super::Figures> },
    Bounds { kind: super::HostKind, why: Option<super::AgentShortfall>, figures: Option<super::Figures> },
    Job { worker: Option<u32>, kind: u32, why: JobWhy, figures: Option<super::Figures> },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskWaitWhy {
    Source(TaskSourceState),
    Refreshing,
    Host,
    Empty,
    Invalid(AccountWhy),
    Untooled { worker: u32 },
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobWhy {
    Short(JobShort),
    Untranslated,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobShort {
    Kind,
    Spec,
    Result,
    Deadline,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskSourceState {
    Asking,
    Granted,
    Later { until: Option<skein_lib::Wall> },
    Limited { until: Option<skein_lib::Wall> },
    Refused,
    NeedsSignIn,
    Misconfigured,
    Unloaded { at: super::AccountPlace, why: super::AccountUnread },
    Cancelled,
    Closing,
    Moving,
}

/// Configured public source offers; no private account identity is carried.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools, reason = "independent configured source offers and cut facts")]
pub struct ProviderOffer {
    /// Stable configured LLM provider number.
    pub provider: u32,
    /// Actual startup key ceiling for this provider's key offer.
    pub key_bytes: u32,
    /// Configured display name, carrying its own text loss.
    pub name: super::DocumentText,
    /// Whether a sign-in source is offered.
    pub sign_in: bool,
    /// Whether a key source is offered.
    pub key: bool,
    /// Whole configured program names within the list bound.
    pub programs: List<Text>,
    /// Whether additional program names were omitted.
    pub programs_cut: bool,
    /// Whether configuration offers a source needing no credential.
    pub none: bool,
    /// Whether configured sign-ins use plan terms.
    pub signed_in_plan: bool,
    /// Whole optional public HTTPS manage target, at most 2,048 bytes.
    pub manage_usage: Option<Box<[u8]>>,
}
/// Availability does not reserve a run's account, host, slots or budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Readiness {
    Usable,
    Unavailable,
    Unknown,
}
/// A provider's readiness for one authorized payer, independent of private account rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PayerReadiness {
    /// Stable configured LLM provider number.
    pub provider: u32,
    /// The authenticated party or a project it may read.
    pub payer: super::AccountUse,
    /// Current observation from the engine selection and host checks.
    pub readiness: Readiness,
    /// Unknown until the engine has program check facts; pending sign-ins are false.
    pub settled: Option<bool>,
}
