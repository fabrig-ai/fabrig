//! The application's in-process port (`jig/docs/design/domain/engine/peers.md`, 3).

use super::Class;
use crate::{
    Carrying,
    numbers::Deployment,
    settings::{Brought, CatalogueModel, Item, ProviderSetting, Setting, WorkerSetting, preview::PreviewValues},
    start::{Failure, Phase},
};
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_contract::{
    ops,
    settings::{CharterFacts, CharterPart, Member, Roster},
};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, List, ReplyTo, Set, Token, Wall};

/// An input from the application.
#[derive(Hash, Debug)]
pub enum In {
    /// Read the allocated numbers and held transcript bytes without advancing work.
    Status {
        request: Token,
    },
    /// Answer the act's synchronous entrance judgement.
    EntranceJudged {
        reply: ReplyTo,
        verdict: ActVerdict,
    },
    /// Install the application's new project charter set.
    Charters {
        set: crate::ProjectCharters,
        followers: Box<[Box<[u8]>]>,
    },
    MoveRecipes {
        root: u64,
        recipes: Box<tasks::Recipes>,
    },
    /// Refuse new decisions while the service drains (domain/engine/restart.md, 5).
    Stopping,
    /// Place nothing while taking every commit (domain/engine/restart.md, 5).
    Settling,
    /// An application asks for one admitted recurring core procedure.
    StartRecurring {
        project: u32,
        authority: tasks::Authority,
        template: tasks::RecurringTemplate,
    },
    /// A person's task in no project (jig/docs/design/domain/authority.md, 6.1).
    PersonTask {
        seed: Box<crate::PersonSeed>,
        executor: tasks::Executor,
        /// None takes what a chat of theirs takes; admission holds it to one account.
        llm: Option<tasks::LlmChoice>,
        spec: tasks::Spec,
        contract: tasks::Contract,
    },
    /// A new deployment funding period, checked against core policy.
    Period {
        project: u32,
        period: u64,
        budget: u64,
        next: Option<Wall>,
    },
    /// A deployment act made by the application, with the application's reply.
    Act {
        act: Box<ops::Act>,
        carrying: Option<Carrying>,
        models: Box<[Box<[u8]>]>,
    },
    /// One page of scope index lines.
    Index {
        owner: Token,
        scopes: List<notes::Scope>,
        most: u32,
    },
    /// One page of recalled entries.
    Recall {
        owner: Token,
        by: notes::Recall,
        page: u32,
    },
    /// Erase the goal scope notes of tasks whose executor is this charter.
    EraseCharterNotes {
        owner: Token,
        charter: u32,
    },
}

impl In {
    /// This input's admission class.
    #[must_use]
    pub const fn class(&self) -> Class {
        match self {
            Self::Act { .. }
            | Self::Period { .. }
            | Self::StartRecurring { .. }
            | Self::Index { .. }
            | Self::Recall { .. }
            | Self::EraseCharterNotes { .. } => Class::New,
            Self::Status { .. }
            | Self::EntranceJudged { .. }
            | Self::Charters { .. }
            | Self::MoveRecipes { .. }
            | Self::PersonTask { .. }
            | Self::Stopping
            | Self::Settling => Class::Taken,
        }
    }
}

/// A same-decision hand-off before the engine's own charter room and act admission.
#[derive(Hash, Debug)]
pub struct JudgeEntrance {
    pub reply: ReplyTo,
    pub roles: Option<Box<RoleChange>>,
    pub settings: Option<Box<SettingsEntrance>>,
}

/// The current roster and the known parties named by the act, in holding order.
/// A proposed member's role is the requested role, not the role they have now.
#[derive(Hash, Debug)]
pub struct RoleChange {
    pub roster: Roster,
    pub proposed: Box<[Member]>,
}

#[derive(Hash, Debug)]
pub struct SettingsEntrance {
    pub items: Box<[Item]>,
    /// Charter, model and limit values (and their defaults) at the base revision.
    pub values: PreviewValues,
    /// The kept names of the projects whose application methods may be affected.
    pub names: Box<[(u32, Box<str>)]>,
}

#[derive(Hash, Debug)]
pub enum ActVerdict {
    Accept,
    NotAPerson { party: u64 },
    Refused { at: u32, setting: Setting, words: Box<[u8]> },
}

/// The latest funding period's boundaries and the policy's spend for a period.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FundingPeriod {
    pub number: u64,
    pub began: Wall,
    pub next: Option<Wall>,
    pub period_spend: u64,
}

/// In-process reads for the application's own decisions (peers.md, 1).
#[derive(Hash, Debug)]
pub enum Read {
    /// As the named payer in no project. A missing or foreign account answers `NotTheirs`.
    PersonAccount { party: u64, account: u32, charter: u32 },
    /// As the deployment, read the live projectless tasks of one charter at Open.
    ProjectlessTasks { charter: u32 },
    /// As the deployment, find its held account for one provider.
    DeploymentAccount { provider: u32 },
    /// Selected direct credential for a named deployment account used by this project.
    DirectAccountSource { account: u32, project: u32 },
    /// The authority the numbered project member's own creation form fills.
    CreatingAuthority { project: u32, party: u64 },
    /// Kept project ceiling and period funding, with the named person's pool.
    ProjectFunding { project: u32, person: u64 },
    /// Which of these project numbers do not currently take requests.
    InactiveProjects { projects: Box<[u32]> },
    /// A project's live, person-requested standing agents, in task number order.
    StandingTasks { project: u32 },
    /// A named task's current context for a trusted application decision, once open.
    TaskContext { task: u64 },
    /// The questions a live conversation can answer, oldest first, once open.
    OpenQuestions { task: u64 },
    /// A bytes parameter of one recipe in a retained work record, once open.
    RecipeParameter { project: u32, work: u64, recipe: Box<[u8]>, parameter: u32 },
    /// Named deployment charters' base words from accepted settings, without overlays.
    DeploymentCharterBases { names: Set<Box<[u8]>> },
}

#[derive(Hash, Debug)]
pub enum Facts {
    PersonAccount(AccountChoice),
    ProjectlessTasks(List<u64>),
    DeploymentAccount(Option<u32>),
    DirectAccountSource(Option<u32>),
    CreatingAuthority(Option<Box<jig_domain_authority::Authority>>),
    ProjectFunding(Option<Box<ProjectFunding>>),
    InactiveProjects(Box<[u32]>),
    TaskContext(Option<Box<ops::RunContext>>),
    OpenQuestions(Box<[AnswerableQuestion]>),
    RecipeParameter(Option<Box<[u8]>>),
    StandingTasks(Box<[StandingTask]>),
    DeploymentCharterBases(Box<[CharterBase]>),
}

/// A question the conversation can name in an answer (engine/vocabulary.status.md, 2.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AnswerableQuestion {
    pub number: u64,
    pub asker: u64,
}

#[derive(Hash, Debug)]
pub struct StandingTask {
    pub task: u64,
    pub label: u32,
    pub charter: Option<Box<[u8]>>,
}

#[derive(Hash, Debug)]
pub struct ProjectFunding {
    pub authority: crate::tasks::Authority,
    pub period: crate::tasks::FundingRecord,
    pub pool: Option<crate::tasks::FundingRecord>,
    pub pool_budget: u64,
}

/// The copyable words and parts of a deployment charter, without its settings or overlay.
#[derive(Hash, Debug)]
pub struct CharterBase {
    pub name: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
}

#[derive(Hash, Debug)]
pub enum AccountChoice {
    NotTheirs,
    Default,
    Held(tasks::LlmChoice),
    Unserved,
}

/// Delivery on the application's Task watch, under the payer's visibility.
#[derive(Hash, Debug)]
pub enum TaskWatch {
    Document(Box<crate::documents::Task>),
    /// Kept at the refused attempt's activity line, not at a later watch construction.
    RunRefused {
        task: u64,
        took: Option<u32>,
        limit: Option<AccountLimit>,
    },
    Ended {
        task: u64,
    },
}

/// A limit may be held without a known reset wall.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccountLimit {
    pub until: Option<Wall>,
}

/// An output to the application, under the mark the engine gives it.
#[derive(Hash, Debug)]
pub enum Out {
    /// The journal's numbering restored at a start.
    Numbered {
        commits: u64,
    },
    /// Each phase as it begins; none once decisions open.
    Start {
        phase: Option<Phase>,
    },
    /// The phase the start stopped in and its first failure.
    Refused {
        phase: Phase,
        failure: Failure,
    },
    /// The settings ready to use after the start's Link pass.
    SettingsRestored {
        revision: u32,
        kept: Box<[Setting]>,
        unnamed: Box<[Setting]>,
        /// The revision's charter facts, with offers resolved at the live limits, for `judges_entrances`.
        charters: Box<[CharterFacts]>,
        /// The same revision's catalogue, for projecting the named part of those charters.
        catalogue: Box<[CatalogueModel]>,
    },
    /// What delegation the start brought, told once as it opens.
    SettingsBrought(Box<Brought>),
    /// Both halves of the connector's catch-up have reported.
    CaughtUp {
        connector: u16,
    },
    /// The deployment's sole owner at startup and whenever that answer changes.
    SoleOwner {
        person: Option<u64>,
    },
    /// A project's spend per period; `None` removes it. Held with `ProjectMade`, now otherwise.
    FundingPolicy {
        project: u32,
        period_spend: Option<u64>,
    },
    /// A project's latest timed period at startup or when the application opens or updates it.
    FundingPeriod {
        project: u32,
        period: FundingPeriod,
    },
    /// A read-only snapshot; allocated numbers can be ahead of durable ones.
    Status {
        request: Token,
        deployment: Box<Deployment>,
        transcript_bytes: u64,
        /// Whether the deployment header still needs to be sealed.
        header_pending: bool,
    },
    /// The application's early refusal of a run's proposal; render it through the staged call as usual.
    RunSettingsRefused {
        to: ReplyTo,
        words: Box<[u8]>,
    },
    /// A task request was refused and has no retained host payload.
    RequestRefused {
        request: Token,
        problem: ops::Problem,
    },
    /// A new project; the root holds this notification until the decision commits.
    ProjectMade {
        project: u32,
        period: FundingPeriod,
    },
    /// Replace the admission table whole (domain/engine/workers.md, 4).
    Workers(Box<[WorkerSetting]>),
    /// Keep current providers for the next start (domain/engine/llm-providers.md, 5).
    Providers(Box<[ProviderSetting]>),
    /// The accepted head of a live settings decision, including non-model edits.
    SettingsHead {
        revision: u32,
        /// The revision's charter facts, with offers resolved at the live limits, for `judges_entrances`.
        charters: Box<[CharterFacts]>,
        /// The same revision's catalogue, for projecting the named part of those charters.
        catalogue: Box<[CatalogueModel]>,
    },
    /// Whole current catalogue, in ascending model-number order.
    Catalogue {
        models: Box<[CatalogueModel]>,
    },
    /// Terminal deployment act answer, released once its decision is durable.
    Acted {
        to: ReplyTo,
        outcome: people::Outcome,
    },
    /// A read for a numbered party, released like the party's own read (peers.md, 1).
    Read {
        reply: ReplyTo,
        answer: Box<crate::reads::Answer>,
        facts: Option<Box<crate::reads::ApplicationFacts>>,
    },
    /// An in-process facts read, ordered with the decision's other held answers.
    Facts {
        reply: ReplyTo,
        facts: Facts,
    },
    TaskWatch(TaskWatch),
    /// Every earlier commit is durable when the journal releases this terminal.
    Drained,
    /// A settled stop has durably kept its restart word (domain/engine/restart.md, 5).
    Restarting {
        wait: Duration,
    },
    RecipesMoved {
        root: u64,
        result: Result<u64, tasks::MoveRefusal>,
    },
    /// The application's charter set was refused whole.
    ChartersRefused {
        project: u32,
        revision: u64,
        fault: crate::ProjectChartersFault,
    },
    /// One page of scope index lines.
    Indexed {
        owner: Token,
        lines: List<notes::Line>,
        more: u32,
    },
    /// One page of recalled entries.
    Recalled {
        owner: Token,
        entries: List<notes::Entry>,
        more: bool,
    },
    /// A note request refused before changing state.
    NotesRefused {
        owner: Token,
        why: notes::Refusal,
    },
    /// Terminal for a charter walk. Counts include only pages erased, even on failure.
    CharterNotesErased {
        owner: Token,
        scopes: u64,
        notes: u64,
        result: Result<(), EraseCharterNotesFailure>,
    },
    /// A brief failed, for the application's log (`domain/engine/briefs.md`, 1.1).
    BriefFailed {
        task: u64,
        failure: brief::GatherFailure,
    },
    /// A task escalation could not be routed.
    RestoreRefused,
}

/// Why a charter walk could not run to completion.
#[derive(Hash, Debug)]
pub enum EraseCharterNotesFailure {
    /// The notes operation and its pending charter request are both occupied.
    Busy,
    /// The engine stopped before the walk finished.
    Stopping,
    /// The store returned something other than the requested page or task record.
    InvalidPage,
    /// The store refused a goal-lines page or an ended task lookup.
    Load(super::store::Failure),
}
