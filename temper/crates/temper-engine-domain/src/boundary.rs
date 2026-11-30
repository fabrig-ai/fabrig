//! Internal work and read continuations of the engine root.

use crate::{CallKey, route::forge_route};
use alloc::boxed::Box;
use jig_domain_core::engine::store as engine_store;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, ReplyTo, Token};
pub(crate) use temper_engine_domain_boundary::delivery_output;
pub use temper_engine_domain_boundary::{
    APPROVALS_SUBJECT, Application, ApplicationAnswer, ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize,
    Approvals, Assignment, BriefBody, BriefKind, BriefSection, CheckpointWhy, Checkpointed, DocumentEdit,
    DocumentsChange, DocumentsCommit, DocumentsItem, DocumentsRead, DocumentsSummary, DocumentsVersion,
    DocumentsVersionsPage, EditedDocument, Event, Fact, ForgeBriefKind, ForgeRead, ForgeReadAnswer, ForgeRepository,
    ForgeStart, ForgeWorkspace, JobDiagnostic, JobDiagnosticEnding, JournalStop, Link, LinkedDocument, Missing,
    OfferedWorkWay, Parts, PartyInput, PartyRequest, Preparation, ProjectChartersDiagnostic, ProjectChartersFault,
    Released, Request, RunDiagnostic, RunRefusalDiagnostic, SetupEnd, SetupOutcome, StartWork, StoreInput,
    StoreRequest, TRIALS_SUBJECT, TaskDetails, TrialRow, TryAnswer, Unsettled, WorkApproval, WorkClassesDiagnostic,
    WorkCommand, WorkFreshness, WorkLlm, WorkWays, WorkWaysState, WorkerInput, WorkerRequest, YourReview,
};
pub use temper_engine_domain_boundary::{
    Call, ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeLlm, ChangeQuestions, DocumentAction,
    EscalationDecision, FindingCall, FindingToolAnswer, FollowCall, FollowToolAnswer, KindValue, MessageForm,
    ProposalDecision, ProposedAction, RedCall, RedToolAnswer, RememberAction, RoleWork, Tool, asking, no_workspace,
};
use temper_engine_domain_forge as forge;

#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "events stay inline in the bounded route queue priced at startup")]
pub(crate) enum Work {
    PartsLoaded {
        waiter: Token,
        result: engine_store::Answer,
    },
    PartsFailed {
        waiter: Token,
        why: jig_domain_core::PartFailure,
    },
    WorkerAsk {
        asking: crate::wire::Asking,
        decoded: Option<Box<crate::wire::Ask>>,
    },
    EngineResume(jig_domain_core::engine::Resume),
    Engine(jig_domain_core::Event),
    JigCall {
        channel: Token,
        call: Box<jig_domain_core::engine::host::Call>,
        from: u32,
    },
    Decoded {
        to: ReplyTo,
        body: Call,
    },
    ForgeRead {
        reply: ReplyTo,
        sign_in: u64,
        scope: people::ApplicationScope,
        query: ForgeRead,
    },
    Connector(jig_domain_contract::Connector, jig_domain_contract::Up),
    EngineStore(engine_store::In),
    #[cfg(test)]
    Tasks(tasks::Event),
    RepairFindings {
        writes: Box<[forge::FindingWrite]>,
    },
    Forge(forge::Event),
    LandingAdmission {
        row: forge::LandingRow,
        names: Box<[forge::Name]>,
    },
    ForgeSettings(skein_lib::Queue<forge::Request>),
    ForgeLimitHold {
        row: forge::LimitHold,
        words: Box<[u8]>,
    },
    ForgeLimitRelease {
        task: u64,
        revision: u64,
    },
    StatusAccount {
        procedure: u64,
    },
    ProjectGoal {
        feed: Box<jig_domain_core::ProjectionFeed>,
        context: Option<Box<jig_domain_contract::projections::ProjectionGoalContext>>,
    },
    GoalSubscribe(forge::Subscriber),
    /// Let `GoalSubscribe` queue its forge subscription before the terminal.
    DocumentsAnswered(Box<forge::Event>),
    AgreedGoal(Box<GoalWords>),
    CloserReportReady {
        task: u64,
    },
    TaskFactsLoaded {
        read: TaskFactsRead,
        row: Option<Box<tasks::TaskRecord>>,
    },
}

#[derive(Hash, Debug)]
pub(crate) struct BriefConnector {
    pub(crate) task: u64,
    pub(crate) kind: u16,
    pub(crate) gatherable: bool,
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

/// Temper's connector parts beside the link's prepared assignment
/// (temper/docs/design/domain/root-translation.md, 2.1).
#[derive(Hash, Debug)]
pub(crate) struct AssignmentParts {
    pub check_timeout: Option<skein_lib::Duration>,
    pub sections: Box<[BriefSection]>,
    pub saved: Box<[u64]>,
    pub workstream: u64,
    pub workspace: ForgeWorkspace,
    pub answered: Box<[crate::CallRecord]>,
    pub transcript_bytes: u64,
}

/// A single archive load can feed both document joins.
#[derive(Hash, Debug)]
pub(crate) struct TaskFactsRead {
    pub(crate) task: u64,
    pub(crate) changes: bool,
    pub(crate) decided: List<Token>,
}

#[derive(Hash, Debug)]
pub(crate) enum Read {
    ChangeDelegate { task: u64, child: u64, step: u64, revision: u64 },
    LandHolder(crate::route::land_offer::ReadHolder),
    History { load: u64, most: u32 },
    TaskFacts(TaskFactsRead),
    GoalWords(Box<GoalWords>),
    SettingsNote { to: Token, call: Box<Call> },
    Parts(Box<temper_engine_domain_views::parts::Flight>),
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
    pub(crate) facts: crate::route::goal::Facts,
}

pub use temper_engine_domain_boundary::{CallInput, IncomingCall};
