//! Internal work and read continuations of the engine root.

use crate::{CallKey, route::forge_route};
use alloc::boxed::Box;
use jig_domain_core::engine::store as engine_store;
use jig_domain_fleet as fleet;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
pub(crate) use temper_engine_domain_boundary::delivery_output;
pub use temper_engine_domain_boundary::{
    APPROVALS_SUBJECT, Application, ApplicationAnswer, ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize,
    Approvals, Assignment, BriefBody, BriefKind, BriefSection, CheckpointWhy, Checkpointed, Event, Fact,
    ForgeBriefKind, ForgeRead, ForgeReadAnswer, ForgeRepository, ForgeStart, ForgeWorkspace, JobDiagnostic,
    JobDiagnosticEnding, JournalStop, Link, Missing, OfferedWorkWay, Parts, PartyInput, PartyRequest, Preparation,
    ProjectChartersDiagnostic, ProjectChartersFault, Released, Request, RunDiagnostic, RunRefusalDiagnostic, SetupEnd,
    SetupOutcome, StartWork, StoreInput, StoreRequest, TRIALS_SUBJECT, TrialRow, TryAnswer, Unsettled, WorkApproval,
    WorkClassesDiagnostic, WorkCommand, WorkFreshness, WorkLlm, WorkWays, WorkWaysState, WorkerInput, WorkerRequest,
    YourReview,
};
pub use temper_engine_domain_boundary::{
    Call, ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeLlm, ChangeQuestions, DocumentAction,
    EscalationChoice, FindingCall, FindingToolAnswer, FollowCall, FollowToolAnswer, KindValue, MessageForm,
    ProposalChoice, ProposedAction, RedCall, RedToolAnswer, RememberAction, Tool, asking, no_workspace,
};
use temper_engine_domain_forge as forge;

#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "events stay inline in the bounded route queue priced at startup")]
pub(crate) enum Work {
    PartsLoaded { waiter: Token, result: engine_store::Answer },
    PartsFailed { waiter: Token },
    CheckResults { task: u64, attempt: u64, results: crate::wire::CheckResults },
    EngineResume(jig_domain_core::engine::Resume),
    Decoded { to: ReplyTo, body: Call },
    ForgeRead { reply: ReplyTo, sign_in: u64, scope: people::ApplicationScope, query: ForgeRead },
    Core(jig_domain_core::Event),
    Connector(jig_domain_contract::Connector, jig_domain_contract::Up),
    EngineStore(engine_store::In),
    Tasks(tasks::Event),
    RepairFindings { goal: u64, writes: Box<[forge::FindingWrite]> },
    People(people::Event),
    Fleet(fleet::Event),
    Forge(forge::Event),
    LandingAdmission { row: forge::LandingRow, names: Box<[forge::Name]> },
    ForgeSettings(skein_lib::Queue<forge::Request>),
    ForgeLimitHold { row: forge::LimitHold, words: Box<[u8]> },
    ForgeLimitRelease { task: u64, revision: u64 },
    StatusAccount { procedure: u64 },
    ProjectGoal(Box<jig_domain_core::ProjectionFeed>),
    GoalSubscribe(forge::Subscriber),
    AgreedGoal(Box<GoalWords>),
    Activate { context: Box<tasks::RunContext>, ready: bool },
    CloserReportReady { task: u64 },
    ChangeFromLoaded { task: u64, row: Option<Box<jig_domain_tasks::TaskRecord>> },
}

#[derive(Hash, Debug)]
pub(crate) struct BriefConnector {
    pub(crate) task: u64,
    pub(crate) kind: u16,
    pub(crate) gatherable: bool,
}

/// Preparation waits for the goal branch before its brief and workspace
/// (temper/docs/design/domain/forge/branches.md, 3).
#[derive(Hash, Debug)]
pub(crate) enum WorkspacePreparation {
    Ready(PreparedWorkspace),
    Brief(Box<jig_domain_contract::parts::Preparation>),
    Workspace { attempt: u64, context: Box<jig_domain_tasks::RunContext> },
}

impl WorkspacePreparation {
    pub(crate) fn prepared(&self) -> &PreparedWorkspace {
        match self {
            Self::Ready(prepared) => prepared,
            Self::Brief(_) | Self::Workspace { .. } => unreachable!("the workspace was answered before claiming"),
        }
    }

    pub(crate) fn into_prepared(self) -> PreparedWorkspace {
        match self {
            Self::Ready(prepared) => prepared,
            Self::Brief(_) | Self::Workspace { .. } => unreachable!("the workspace was answered before claiming"),
        }
    }
}

#[derive(Hash, Debug)]
pub(crate) struct PreparedWorkspace {
    pub(crate) workspace: forge_route::RunWorkspace,
    pub(crate) claim_names: Box<[forge::Name]>,
}

/// A claimed job's workspace items, kept for every offer of its attempt: a
/// worker that answers busy has the same attempt placed again (jig's
/// `domain/engine/executors.md`, 5). They go when the attempt answers or its
/// assignment is dropped, as the link's job does.
#[derive(Hash, Debug)]
pub(crate) struct JobWorkspace {
    pub(crate) attempt: u64,
    pub(crate) workspace: ForgeWorkspace,
    /// Offered to a worker at least once, so it awaits a worker's answer.
    pub(crate) offered: bool,
}

pub(crate) use jig_domain_hub_link::Payload;

/// Temper's connector parts beside the link's prepared assignment
/// (temper/docs/design/domain/root-translation.md, 2.1).
#[derive(Hash, Debug)]
pub(crate) struct AssignmentParts {
    pub sections: Box<[BriefSection]>,
    pub saved: Box<[u64]>,
    pub workstream: u64,
    pub workspace: ForgeWorkspace,
    pub answered: Box<[crate::CallRecord]>,
}

#[derive(Hash, Debug)]
pub(crate) enum Read {
    ChangeDelegate { task: u64, child: u64, step: u64, revision: u64 },
    LandHolder(crate::route::land_offer::ReadHolder),
    History { load: u64, most: u32 },
    ChangeFrom { task: u64 },
    GoalWords(Box<GoalWords>),
    SettingsNote { to: Token, call: Box<Call> },
    Parts(Box<crate::route::parts::Flight>),
    Document(Box<crate::route::document::DocumentRead>),
    CloserReport(Box<forge_route::goal_report::Flight>),
    Remember(Box<crate::route::remember::RememberRead>),
}

#[derive(Hash, Debug)]
pub(crate) struct GoalWords {
    pub(crate) to: Token,
    pub(crate) key: CallKey,
    pub(crate) words: Box<[u8]>,
    pub(crate) recipe: Option<Box<[u8]>>,
    pub(crate) person: u64,
    pub(crate) position: u64,
    pub(crate) person_words: Box<[u8]>,
}
