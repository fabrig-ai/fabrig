//! Internal work and read continuations of the engine root.

use crate::route::forge_route;
use alloc::boxed::Box;
use skein_lib::Token;
pub(crate) use temper_engine_domain_boundary::delivery_output;
pub use temper_engine_domain_boundary::{
    APPROVALS_SUBJECT, Application, ApplicationAnswer, ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize,
    Approvals, Assignment, BriefBody, BriefKind, BriefSection, CheckpointWhy, Checkpointed, CopyChangedFile,
    CopyChanges, CopyChangesQuery, CopyFileChange, CopyFileRename, CopyLineCounts, CopyLines, CopySince, DocumentEdit,
    DocumentsChange, DocumentsCommit, DocumentsItem, DocumentsRead, DocumentsSummary, DocumentsVersion,
    DocumentsVersionsPage, EditedDocument, Event, Fact, FollowNeed, ForgeBriefKind, ForgeRead, ForgeReadAnswer,
    ForgeRepository, ForgeStart, ForgeWorkspace, HandedFilePiece, HandedFileResult, HeldAreas, JobDiagnostic,
    JobDiagnosticEnding, JournalStop, Link, LinkedDocument, Missing, OfferedWorkWay, Parts, PartyInput, PartyRequest,
    Preparation, ProjectChartersDiagnostic, ProjectChartersFault, Released, Request, RunDiagnostic,
    RunRefusalDiagnostic, SetupEnd, SetupOutcome, StartChat, StartWork, StockKind, StoreInput, StoreRequest,
    TRIALS_SUBJECT, TakenFile, TakenStock, TaskDetails, TrialRow, TryAnswer, Unsettled, WaysAnswer, WaysBatchAnswer,
    WaysBatchRead, WorkApproval, WorkClassesDiagnostic, WorkFreshness, WorkLlm, WorkWays, WorkWaysState, WorkerInput,
    WorkerRequest, YourReview,
};
pub use temper_engine_domain_boundary::{
    Call, ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeLlm, ChangeQuestions, DocumentAction,
    EscalationDecision, FindingCall, FindingToolAnswer, FollowCall, FollowToolAnswer, KindValue, MessageForm,
    ProposalDecision, ProposedAction, RedCall, RedToolAnswer, RememberAction, RoleWork, StartCall, Tool, WaysRead,
    asking, no_workspace,
};

pub(crate) use temper_engine_domain_boundary::routing::{GoalWords, Work};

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
    pub in_work: bool,
    pub sections: Box<[BriefSection]>,
    pub saved: Box<[u64]>,
    pub workstream: u64,
    pub workspace: ForgeWorkspace,
    pub answered: Box<[crate::CallRecord]>,
    pub transcript_bytes: u64,
}

/// A single archive load can feed both document joins.

#[derive(Hash, Debug)]
pub(crate) enum Read {
    ChangeDelegate { task: u64, child: u64, step: u64, revision: u64 },
    LandHolder(crate::route::land_offer::ReadHolder),
    History { load: u64, most: u32 },
    HandedFile(crate::route::handed_file::Flight),
    GoalWords(Box<GoalWords>),
    SettingsNote { to: Token, call: Box<Call> },
    Parts(Box<temper_engine_domain_views::parts::Flight>),
    Document(Box<crate::route::document::DocumentRead>),
    CloserReport(Box<forge_route::goal_report::Flight>),
    Remember(Box<crate::route::remember::RememberRead>),
}

pub use temper_engine_domain_boundary::{CallInput, IncomingCall};
