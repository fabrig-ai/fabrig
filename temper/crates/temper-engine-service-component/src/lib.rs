//! The engine component and its service (temper/docs/design/protocol/services.md, 4).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;

#[rustfmt::skip]
mod generated {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "generated outbound translations uniformly borrow the domain value"
    )]
    pub(crate) mod client_wire;
}
use alloc::boxed::Box;

pub use temper_engine_domain::{JobDiagnostic, JobDiagnosticEnding, RunRefusalDiagnostic};
pub mod diagnostics;
pub mod forge;
pub mod forges;
pub use forge::ForgeRuntime;
#[cfg(test)]
pub use temper_engine_service_startup::startup;
#[cfg(test)]
pub use temper_engine_service_stock::stock;
pub use temper_engine_service_vocabulary::*;
pub use temper_protocol_records_forge::NotConnected;
pub use temper_service_core::long_pass;
pub mod system;
pub use system::{STAGES, Service, Stage, iterate, iterate_stage};
pub mod store;
#[cfg(test)]
mod tests;
pub use temper_service_core::tokens;

pub mod accounts;
pub mod clients;
pub use jig_protocol_engine_clients_http::server;

pub mod workers;
pub use accounts::AccountsRuntime;
mod core_wait;
pub use core_wait::CoreWait;
pub use temper_engine_domain::JournalStop;
pub mod engine;
pub use engine::Engine;
mod lay_stop;
pub mod limit_settings;
mod opened;
mod places;
mod route;
mod runtime;
pub use places::PlaceIo;
pub mod checkpoint;
#[doc(hidden)]
pub mod setup;
mod start_refusal;
mod stop;
pub mod upgrade;
pub use start_refusal::{refused_row_start, refused_start};
pub use store::{UnreadableRow, wires};
pub use temper_engine_domain::loads::{Failure as LoadFailure, Kind as RestoreRangeKind};
pub use tools::{render_for_task, render_for_task_page, settings_note};
/// How the service ended (protocol/service-routing.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum End {
    Drained,
    Laid,
    Aborted,
    Stopped(Stop),
}
/// Why the service stopped; failed startup names its configuration paths.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    /// A full encoded transcript frame exceeded the page bound before data IO.
    FrameTooLarge {
        number: u64,
        task: u64,
        bytes: u32,
        limit: u32,
    },
    Journal {
        why: JournalStop,
    },
    /// A failed commit's cause, after the root's Uncommitted policy
    /// (temper/docs/design/protocol/store-versions.md, 1).
    CommitFailed {
        number: u64,
        why: CommitStop,
    },
    Start(Problems),
    /// A lowered setting cannot hold the durable work restored at this start.
    LimitRestore {
        name: &'static [u8],
        kind: limit_settings::LimitKind,
        configured: u64,
        held: u64,
    },
    /// A stock-readable row is past a setting's lowered codec bound. Both
    /// figures in `bound` are in that setting's units; `held` is the least
    /// figure admitting the record (temper/docs/design/protocol/configuration/limit-settings.md, 3).
    CodecRestore {
        bound: jig_protocol_store::codec::Lowered,
        kind: limit_settings::LimitKind,
        row: Option<jig_protocol_store::restore::RowSite>,
    },
    /// jig's start refused a fit at `phase` (jig jig/docs/design/domain/engine/restart.md).
    StartRefused {
        phase: Option<jig_domain_core::start::Phase>,
        failure: jig_domain_core::start::Failure,
    },
    /// A restored charter does not fit (temper/docs/design/domain/agent/room.md, 4.1).
    Room(temper_engine_domain::room::Refusal),
    /// A startup page could not be read: the root's range kind, and the store's
    /// typed cause where the store gave one (jig-protocol-store `restore::Failure`).
    RestorePage {
        range: RestoreRangeKind,
        failure: Option<jig_protocol_store::restore::Failure>,
    },
    /// The forge's restored records do not fit its limits, at `phase`.
    ForgeFit {
        phase: Option<jig_domain_core::start::Phase>,
        failure: temper_engine_domain_forge::RestoreFit,
    },
    /// Converting the branch would drop unsettled entries.
    BranchWrites(temper_engine_domain_forge::Name, usize),
    /// A restored forge record links to a target the start does not hold, at `phase`.
    ForgeLink {
        phase: Option<jig_domain_core::start::Phase>,
        link: temper_engine_domain_forge::MissingLink,
    },
    /// The deployment's namespace binding was refused.
    Binding,
    /// A current stored setting names a retired value or number.
    Setting(temper_engine_domain_forge::settings::SettingKey),
    /// The store refuses this start (jig's protocol/store/records.md, 3 and protocol/store/opening.md).
    StoreOpen {
        why: jig_protocol_store::OpenRefusal,
    },
    /// A temper row refused decoding at restart (protocol/store-restart.md, 1).
    StoreRow {
        row: UnreadableRow,
    },
    Listener {
        listener: Listening,
        address: Option<skein_io::Addr>,
        error: Option<skein_io::Error>,
    },
    /// The webhooks listener failed.
    Hooks,
}
use jig_protocol_config::Problems;

pub use skein_forge_setup::reconcile::{Stage as SetupStage, Why as SetupWhy};

/// A startup setup failure contains only closed, credential-free values.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetupStopped {
    NotPrepared,
    Stopped { plan: SetupPlan, step: SetupStep },
    Missing,
    Busy,
    Full(temper_engine_domain_forge::ForgeFull),
    Removal { path: Box<[u8]>, errno: i32 },
    Unreadable { path: Box<[u8]>, why: HandoverUnread },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetupPlan {
    Create,
    Reconcile,
    TakeOver,
    Adopt,
}
/// Closed file refusals carry no file contents.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HandoverUnread {
    NotAFile,
    TooLarge,
    Unsafe(skein_io::file::Unsafe),
    Kernel(i32),
}
#[derive(Debug)]
pub struct HandoverRead {
    pub forge: u16,
    pub run: skein_lib::Token,
    pub path: Box<[u8]>,
    pub max: u32,
}
#[derive(Debug)]
pub struct HandoverRemoval {
    pub forge: u16,
    pub run: skein_lib::Token,
    pub path: Box<[u8]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetupStep {
    pub stage: skein_forge_setup::reconcile::Stage,
    pub why: skein_forge_setup::reconcile::Why,
}

/// Operator diagnostics taken by the shell (protocol/forge/engine.md, 3).
#[derive(PartialEq, Eq, Debug)]
pub enum Note {
    LayRefused {
        why: LayRefusal,
    },
    LayCommitRefused {
        number: u64,
        why: CommitStop,
    },
    StoreRequestRefused(LoadRefusal),
    ProjectCharters(temper_engine_domain::ProjectChartersDiagnostic),
    WorkClassesUnreadable(temper_engine_domain::WorkClassesDiagnostic),
    UnreadableAreas {
        project: u32,
        commit: skein_forge::api::Commit,
    },
    ForgeTable {
        words: Box<[u8]>,
    },
    /// One long start-step observation (protocol/service-process.md, 1.3).
    StartWaiting {
        line: Box<[u8]>,
    },
    /// The start's erasure of the retired drafter's notes.
    DrafterNotes {
        line: Box<[u8]>,
    },
    /// A client stream closed on its queue or translation bound (client/engine.md).
    ClientStreamFailed {
        sign_in: u64,
        why: StreamFailure,
    },
    /// A client watch ended on a translation refusal (jig/docs/design/protocol/client/README.md, 5).
    ClientWatchFailed {
        sign_in: u64,
        why: jig_client_protocol_wire::Problem,
    },
    /// A configured charter may differ from the store's settings (protocol/configuration/worker.md, 1).
    StartupWarning {
        line: Box<[u8]>,
    },
    /// The gate has kept a party's input for at least 1 s (protocol/service-process.md, 1.2).
    CoreWaiting {
        why: CoreWait,
    },
    CoreAnswers,
    /// A forge's link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 1).
    ForgeLink {
        forge: u16,
        note: temper_engine_domain_forge::LinkNote,
    },
    /// A person's own link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 2).
    PersonLink {
        forge: u16,
        person: u64,
        note: temper_engine_domain_forge::PersonLinkNote,
    },
    /// A train's task make was refused (domain/landing-forming.md, 3).
    LandingRefused {
        task: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        why: Box<[u8]>,
        changes: Box<[u64]>,
    },
    LandingTableRefused {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        limit: u32,
        holders: Box<[u64]>,
        changes: Box<[u64]>,
    },
    LandingRead(temper_engine_domain_forge::LandingReadNote),
    /// Start's Link repairs (domain/landing-forming.md, 4).
    LinkDisagreed {
        change: u64,
        named: u64,
        landing: Option<u64>,
    },
    ConversionAskDropped {
        change: u64,
        landing: u64,
        kind: &'static str,
    },
    LandingUnmade {
        task: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        changes: Box<[u64]>,
        settled_entries: Box<[u64]>,
        readback: bool,
        landed: Box<[u64]>,
        unrecorded: Box<[u64]>,
    },
    HoldDropped {
        name: temper_engine_domain_forge::Name,
        task: u64,
    },
    /// The engine's hello refusal, suppressed until its words change (protocol/cluster.md, 3).
    HelloRefused {
        channel: u64,
        text: Box<[u8]>,
    },
    /// A failed answer accepted by the hub, for stderr only (domain/worker/hosted-runs.md, 1.3).
    RunFailed(temper_engine_domain::RunDiagnostic),
    /// A refused assignment accepted by the hub, for stderr only (domain/worker/hosted-runs.md, 1.3).
    RunRefused(RunRefusalDiagnostic),
    /// A failed or refused job accepted by the engine (domain/worker/jobs.md).
    JobAnswered(JobDiagnostic),
    ReadRefused {
        task: u64,
        attempt: u64,
        tool: Box<[u8]>,
        layer: &'static str,
        reason: &'static str,
        findings: Box<[jig_domain_core::authority::Finding]>,
        error: Option<skein_forge::api::Error>,
        job: Option<skein_forge::api::JobAttempt>,
    },
    /// A brief section's forge read failed (temper/docs/design/domain/forge/change/repairs.md).
    BriefReadRefused {
        task: u64,
        section: &'static [u8],
        stage: &'static str,
        reason: &'static str,
        heads: Option<(skein_forge::api::Commit, skein_forge::api::Commit)>,
        error: Option<skein_forge::api::Error>,
    },
    /// A branch head did not fit (temper/docs/design/domain/forge/keeping-up.md, 1).
    HeadRefused {
        task: Option<u64>,
        words: Box<[u8]>,
    },
    /// A whole brief failed with its count and fixed reason (jig/docs/design/domain/engine/briefs.md, 1.1).
    BriefFailed {
        task: u64,
        counts: &'static str,
        reason: Box<[u8]>,
    },
    /// A decoded call that could not enter the engine's admission room.
    CallAdmissionRefused {
        task: u64,
        attempt: u64,
        tool: Box<[u8]>,
        layer: &'static str,
        reason: &'static str,
    },
    /// One job finished before the store opened (jig's protocol/store/jobs.md, 3).
    Ran {
        of: jig_protocol_store::Owner,
        job: Box<str>,
        rows: u64,
        commits: u64,
        counts: Box<[jig_protocol_store::JobCount]>,
    },
    /// A bounded reset diagnostic (temper/docs/design/protocol/setup/playground.md).
    Playground {
        line: Box<[u8]>,
    },
    /// A listener bound its address (protocol/cluster.md, 3).
    Listening {
        listener: Listening,
        addr: core::net::SocketAddr,
    },
    /// Figures given to the host (protocol/configuration/figures.md, 2).
    WorkerFigures {
        limits: u32,
        endpoints: u32,
        revision: FiguresRevision,
    },
    WorkerFiguresTaken {
        worker: Box<[u8]>,
    },
    /// An accepted opening's agreed versions (protocol/wires.md, 4).
    WorkerTold {
        worker: Box<[u8]>,
        version: u16,
        wait: Option<skein_lib::Duration>,
    },
    /// A pause ask the worker's channel cannot carry (protocol/wires.md, 4).
    WorkerUnpaused {
        worker: Box<[u8]>,
        version: u16,
        mode: jig_domain_link::PauseMode,
    },
    WorkerOpened {
        worker: Box<[u8]>,
        converted: skein_lib::List<Box<str>>,
    },
    /// A refusal at the opening, including skein's pre-credential refusal.
    WorkerOpeningRefused {
        worker: Option<Box<[u8]>>,
        reason: u16,
        text: Box<[u8]>,
    },
    WorkerLost {
        worker: Option<Box<[u8]>>,
        channel: skein_lib::Token,
        why: EngineWorkerLoss,
    },
    /// A record the engine's link did not send (protocol/cluster.md, 3).
    WorkerUnsent {
        worker: Box<[u8]>,
        channel: skein_lib::Token,
        unsent: jig_protocol_engine_workers::Unsent,
    },
    WorkerUnread {
        worker: Box<[u8]>,
        kind: jig_protocol_worker_wire::Kind,
        text: Box<[u8]>,
    },
    /// An opening ended, suppressed by name and reason until hello (protocol/cluster.md, 3).
    WorkerOpeningEnded {
        worker: Option<Box<[u8]>>,
        why: EngineWorkerLoss,
    },
    /// A workers' listener failed, reported at once (protocol/cluster.md, 3).
    WorkerListenerFailed {
        address: Option<skein_io::Addr>,
        error: Option<skein_io::Error>,
    },
    ForgeLacking {
        number: u16,
        names: Box<[u8]>,
    },
    /// A set-up ask refused by admission or the box link (protocol/forge/engine.md, 8).
    SetUpRefused {
        number: u16,
        why: temper_engine_domain_forge::SetUpRefusal,
    },
    /// A diagnostic from the box link (protocol/forge/engine.md, 8).
    BoxLink {
        line: Box<[u8]>,
    },
    ForgeStopped {
        number: u16,
        why: skein_forge_connection::Stopped,
    },
    ForgeSetupStopped {
        number: u16,
        why: SetupStopped,
    },
    ForgeNotConnected {
        number: u16,
        why: NotConnected,
    },
    /// An unresolved results origin, named within bounded log memory (protocol/forge/README.md, 2.6).
    GitHubLogOriginUnresolved {
        origin: skein_forge::github::redirect::Origin,
    },
    /// An entry newly unable to serve a forge sign-in meta (protocol/openid-provider.md, 7).
    ForgeSignIn {
        number: u16,
        client: Box<[u8]>,
        why: clients::forge_sign_in::Unserved,
    },
    /// A refused job-log redirect, with no signed path or query (protocol/forge/README.md, 2.6).
    ForgeOrigin {
        number: u16,
        origin: skein_forge::github::redirect::Origin,
    },
    ForgeIgnoredPush {
        number: u16,
        repository: u64,
    },
    ForgeUnkept {
        number: u16,
        installation: u64,
    },
    ForgeLogReading {
        number: u16,
    },
    ForgeLogFailed {
        number: u16,
        error: skein_forge::api::Error,
    },
    ForgeLogGap {
        number: u16,
    },
}

/// The setting that caused a composition (temper/docs/design/protocol/configuration/figures.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FiguresRevision {
    Agents(u32),
    Limits(u32),
}

/// The engine's listeners (protocol/cluster.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Listening {
    /// The clients' HTTP server.
    Clients,
    /// The workers' socket listener.
    Workers,
    /// The forge webhooks listener.
    Webhooks,
}

pub use temper_service_core::Refusal;

pub use jig_protocol_engine_workers::Loss as EngineWorkerLoss;
pub use jig_protocol_worker_wire::Loss as WorkerLoss;
pub use jig_protocol_worker_wire::Reason as WorkerRefusalReason;
pub use skein_channel::Closed as WorkerClosed;

pub use temper_engine_domain::Unsettled;

/// A stream edge or translation refusal (jig/docs/design/protocol/client/README.md, 5).
pub use jig_protocol_engine_clients::StreamFailure;
