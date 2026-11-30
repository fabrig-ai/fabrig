//! The core's vocabulary: what crosses its edge (jig/docs/design/domain/engine/README.md, section 3).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::must_use_candidate, reason = "the vocabulary exposes the core's existing value operations")]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]

extern crate alloc;

pub mod accounts;
pub mod acts;
pub mod admission;
pub mod authority;
pub mod brief;
pub mod documents;
pub mod effects;
pub mod engine;
pub mod fleet;
pub mod inbox;
pub mod limits;
pub mod notes;
pub mod numbers;
pub mod people;
pub mod public;
pub mod reads;
pub mod runs;
pub mod settings;
pub mod spend;
pub mod start;
pub mod stored;
pub mod tasks;
pub mod translate;
pub mod views;
pub mod vocabulary;
pub mod waits;

pub use jig_domain_contract::ops::Actor;
pub use jig_domain_tasks::{Guide, RunSources};

pub use crate::{
    admission::{
        amendments::TaskAmendDenied,
        policy::{grants_to_authority, snapshot as policy_snapshot},
    },
    documents::{
        Offered,
        parts::{MadePart, PartAsk, PartFailure, PartInputs, PartKind, PartsAsk, RowPart},
    },
    effects::{
        EffectKey, EffectOrigin, EffectPurpose,
        connector::PersonSeed,
        projections::{
            MilestoneId, ProjectionFeed, ProjectionGoal, ProjectionGoalHot, ProjectionKey, ProjectionMilestone,
            ProjectionRecord, ProjectionTask, ProjectionTaskHot, projection_record_bytes,
        },
    },
    limits::{
        CORE_SECTIONS, DOCUMENT_HEADING_BYTES, DOCUMENT_PATH_BYTES, DOCUMENT_PRIORITY, brief_holds_documents,
        charter_owned_bytes, overlay_owned_bytes, parts_owned_bytes, policy_owned_bytes, valid,
    },
    numbers::{Counters, Deployment, Family, fresh},
    public::{
        PublicAnswer, PublicApplication, PublicBoard, PublicCard, PublicCounts, PublicDocument, PublicExecutor,
        PublicGoal, PublicHold, PublicLine, PublicPhase, PublicProject, PublicProjects, PublicRead,
    },
    reads::{ProposalRead, SettingsAnswer, SettingsRead},
    runs::{
        brief_text::{BriefPart, BriefTextLimits},
        conversation::{DeliveryOutcome, Settled, SettledAnswer, SettledCall},
        delegation::{Delegate, Dependency, ProcedureStep, StepEnd, StepNotice},
        host_rule::HostRule,
        live::LiveAsk,
        state::{
            EFFORT_BYTES, EFFORTS, MODEL_DESCRIPTION_BYTES, MODEL_NAME_BYTES, Model, RunCharter, RunPolicy, Speed,
            most_costly, reserve_floor,
        },
        transcript_text::TranscriptRow,
    },
    settings::{
        charters::{Charter, CharterPart, Document},
        project_charters::{ComposedCharter, ProjectCharter, ProjectCharters, ProjectChartersFault},
        templates::Template,
    },
    start::{Census, HeldLimit, Linked, ReadResults, Restore, RestoreRange, restore_cursor},
    stored::{
        CallKey, CallPart, CallRecord, CallReplay, CoreKey, CoreRecord, CurrentWindow, EscalationDecisionRecord, Key,
        Made, PartKey, PartRecord, ProposalDecisionRecord, Record, RunProof, TerminalRecord, TurnProof, TurnRecord,
    },
    translate::{authority_to_people, pattern_to_people, people_authority, requirement_to_authority, task_authority},
    vocabulary::{
        Assignment, Carried, Carrying, CoreBriefBudgets, HoldingsRefusal, Limits, PublicIndexLimits, RetentionLimits,
        Timer, ToolFamily, ToolKind, WatchRefusal, Write,
    },
    waits::{
        AtBound, Bound, Figures, Nearest, ReportRefusal, Reported, ReportedBound, Thing, Unbounded, Wait, WaitKind,
        WaitObject, Waits,
    },
};

use alloc::boxed::Box;
use jig_domain_accounts::{Kind, Ways};

/// Policy copied into a later project (protocol/configuration-engine.md, 1; domain/model.md, 6.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ConfiguredPolicy {
    pub name: Option<Box<[u8]>>,
    pub policy: authority::Policy,
    pub permissions: Box<[people::PermissionRole]>,
    pub templates: Box<[people::TemplateOverride]>,
}

/// One first-start project seed (protocol/configuration-engine.md, 1; domain/model.md, 6.1).
#[derive(Clone, Hash, Debug)]
pub struct SeedProject {
    pub number: u32,
    pub name: Box<str>,
    pub policy: ConfiguredPolicy,
}

/// Application-supplied initial core state, in jig's vocabulary
/// (`domain/engine/restart.md`; `protocol/configuration-engine.md`, 1).
#[derive(Clone, Debug)]
pub struct Config {
    /// The application build name (domain/tasks/lifecycle.md, 12.1).
    pub build: Box<str>,
    /// Identity committed with the first decision.
    pub deployment: [u8; 16],
    /// Deterministic task scheduling seed.
    pub seed: u64,
    /// Workers share this engine's process and cannot outlive it.
    pub workers_in_process: bool,
    /// The engine's own worker number; none when it runs no agents.
    pub own_worker: Option<u32>,
    /// Normal retained turns per attempt in the deployment's hub.
    pub hub_turns: u32,
    /// Initial authenticated owners.
    pub owners: Box<[people::InitialOwner]>,
    /// Configured deployment acts for each connector (domain/people/acts.md, 3).
    pub grants: Box<[people::ActGrant]>,
    /// Configured authority and policy.
    pub defaults: settings::Defaults,
    /// Optional capability defaults for one charter, supplied by the application.
    pub charter_capabilities: Option<settings::CharterCapabilities>,
    /// Hosted charter room, expressed in codec-independent sizing terms.
    pub charter_room: Option<settings::charter_room::Room>,
    /// Measured fixed-part and rendered brief admission, independent of the hosted encoding bound.
    pub charter_admission: Option<settings::charter_room::HostPart>,
    /// Application constants, checked but never changed.
    pub fixed_providers: Box<[settings::ProviderSetting]>,
    /// An application's kinds of settings (domain/engine/settings-application.md, 1).
    pub kinds: Box<[settings::Kind]>,
    /// Deployment and run settings retained by the core.
    pub settings: Settings,
    /// Projects used only by the first start (protocol/configuration-engine.md, 1).
    pub seed_projects: Box<[SeedProject]>,
    /// Numbered connectors the application routes for task lifecycle handoffs.
    pub connectors: Box<[u16]>,
    /// Application job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
    pub jobs: Box<[jig_domain_link::JobBound]>,
    /// Connectors' procedures that start kept (jig/docs/design/domain/connectors-procedures.md, 1.1).
    pub kept_starts: Box<[jig_domain_tasks::KeptStart]>,
    /// Whether people answer directly in their inbox.
    pub person_answers: bool,
    /// Application task-row parts (domain/engine/views.md, 2).
    pub parts: Box<[PartKind]>,
}

/// Deployment and current catalogue settings used by core decisions.
#[derive(Clone, Hash, Debug)]
pub struct Settings {
    pub endpoints: Box<[EndpointFacts]>,
    /// Provider number for the application's services.
    pub deployment_provider: u16,
    /// The current catalogue by number: row `i` is setting `i + 1`, including holes
    /// (domain/engine/settings-catalogue.md, 1; authority.md, 3; domain/tasks/README.md, 3).
    pub models: Box<[Model]>,
    /// Maximum committed conversation bytes resumed whole.
    pub resume_bytes: u32,
    /// Maximum transcript text retained for a fresh run's brief.
    pub tail_bytes: u32,
    /// Jig's one-bit authority family for each engine tool.
    pub tools: ToolFamilies,
    /// Tool names whose calls belong to the task's requester alone (domain/engine/briefs.md, 2.1).
    pub private_tools: Box<[Box<[u8]>]>,
    /// Configured LLM providers, for the accounts child (accounts.md, 3.1).
    pub llm_providers: accounts::Providers,
    /// Actual client key ceiling, supplied by startup after protocol limits are checked.
    pub key_bytes: u32,
    /// The driver's redirect bound: the most bytes a pasted sign-in address may have.
    pub redirect_bytes: u32,
}

impl Settings {
    /// The provider's credential endpoint, where configured (protocol/configuration-engine.md, 1).
    #[must_use]
    #[expect(clippy::manual_find, reason = "the strict subset iterates without a closure")]
    pub fn direct_endpoint(&self, provider: u32) -> Option<&EndpointFacts> {
        for endpoint in &self.endpoints {
            if endpoint.direct.contains(&provider) {
                return Some(endpoint);
            }
        }
        None
    }
}

/// Jig's authority bits for the engine's tool families.
#[derive(Clone, Copy, Hash, Debug)]
pub struct ToolFamilies {
    pub delegate: authority::Tools,
    pub message: authority::Tools,
    pub control: authority::Tools,
    pub decide: authority::Tools,
    pub propose: authority::Tools,
    pub subscribe: authority::Tools,
    pub effect: authority::Tools,
    pub note: authority::Tools,
    pub recall: authority::Tools,
    pub read: authority::Tools,
    pub settings: u64,
    /// An application's tools for a run that explains to its person (authority.md, 3).
    pub ask: authority::Tools,
}

/// Connector number reserved for the core's recurring and gathering procedures (domain/tasks/README.md, 5).
pub const RECURRING: u16 = u16::MAX;

/// Gathering procedure code (jig/docs/design/domain/tasks/gatherings.md, section 2).
pub const GATHERING: u32 = 2;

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
            authority::Tools(self.settings),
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
        delegate: authority::Tools(1),
        message: authority::Tools(2),
        control: authority::Tools(4),
        decide: authority::Tools(8),
        propose: authority::Tools(16),
        subscribe: authority::Tools(32),
        effect: authority::Tools(64),
        note: authority::Tools(128),
        recall: authority::Tools(256),
        read: authority::Tools(512),
        settings: 1024,
        ask: authority::Tools(2048),
    };
}

/// Endpoint identity used to check model settings (domain/engine/settings-catalogue.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EndpointFacts {
    /// Providers that name this endpoint for added models (domain/engine/settings-catalogue.md, 1).
    pub providers: Box<[u32]>,
    /// Providers that name this endpoint as their direct way (protocol/configuration-engine.md, 1).
    pub direct: Box<[u32]>,
    pub number: u32,
    pub dialect: u32,
    pub program: Option<Box<[u8]>>,
}

impl Settings {
    #[must_use]
    pub fn model_ways(&self, model: &Model) -> Ways {
        Ways {
            program: model.program.is_some(),
            direct: model.program.is_none() || self.direct_endpoint(model.provider).is_some(),
        }
    }

    #[must_use]
    pub fn model_endpoint(&self, model: &Model, kind: Kind) -> Option<u32> {
        if !self.model_ways(model).allows(kind) {
            return None;
        }
        if kind == Kind::Program || model.program.is_none() {
            Some(model.endpoint)
        } else {
            Some(self.direct_endpoint(model.provider)?.number)
        }
    }
}
