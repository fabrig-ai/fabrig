//! Temper's engine root composes jig's core and the forge connector.
//! Routing, translation, assembly and the store adapters follow
//! jig's domain/root.md; skein-lib's journal is the only output path.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;
mod admission;
mod archive;
mod assemble;
mod boundary;
use temper_engine_domain_boundary::budget;
mod changes_from;
mod deadline;
mod decided;
use temper_engine_domain_boundary::decision;
mod deployment_charters;
mod domain;
mod engine;

mod limits;
mod link;
pub use temper_engine_domain_store::loads;
mod start_wait;
mod store_route;
pub use temper_engine_domain_forge::{Push, PushAnswer};
mod rehearsal;
pub mod room;
pub use rehearsal::{LaterChange, ReplacedModels, UseOfLater};
mod route;
pub use route::findings::{
    document as findings_document, file_finding, hand_finding, holder as finding_holder, read as finding_read,
    stands as area_stands, triage_finding,
};
mod settling;
mod stopping;
use temper_engine_domain_store as store;
#[cfg(test)]
mod tests;
mod translate;
pub mod wire;
pub use decision::{
    BaseRow, Counters, Decision, Delivery, Journal, JournalOutput, Limits as JournalLimits, StartResume, accept_routed,
    commit, committed, fresh, resume, uncommitted, valid as journal_valid,
};
pub use store::{
    CallAnswer, CallKey, CallRecord, Changed, CoreRange, Deployment, DocumentOutcome, DocumentRefusal, Documented,
    EscalationDecisionRecord, Family, Key, NoteFamily, OpenedTerm, OpenedWire, PartsAnswer, ProposalDecisionRecord,
    Range, Record, RememberDid, RememberRefusal, Remembered, RunProof, TerminalRecord, TurnProof, TurnRecord,
    WorkerOpening, WorkerStatement, Write, record_bytes,
};

pub use admission::{completes, try_step};
pub use boundary::Request as Output;
pub use boundary::*;
pub use deadline::{Due, due};
pub use deployment_charters::snapshot_after as deployment_charters_after;
pub use domain::{Domain, StartStop, fire, release, step};
pub use jig_domain_core::{
    CarriedModels, Charter, Delegate, Dependency, Model, ProcedureStep, RunCharter, RunPolicy, StepEnd,
};
pub use limits::{
    BriefBudgets, BriefLimits, FACTS, Limits, TRANSCRIPT_TAIL_BYTES, VIEWS, WATCHES_PER_STREAM, core_limits,
    default_watermark, policy_row_bound, row_bound, valid, views_for,
};
pub use link::{inbox_sender, inbox_words, inbox_words_bounded};
pub use route::forge_route::role_files::{RoleAct, RoleRefusal};
pub use route::{Approval, AskHow, Freshness, Gate, HostDelivery, HostRequest, LandingRule, adopt_repository_part};
pub use temper_engine_domain_forge::commit_text;
pub use temper_engine_domain_see::{
    ForgePerson, OfferedModel, PersonForge, ProjectPerson, RepositoryIdentity, SeeAnswer, SeeAreaSource, SeeAreas,
    SeeChecks, SeeGates, SeeLanding, SeeName, SeeNames, SeeNotRead, SeePerson, SeeProposal, SeeRead, SeeRepository,
    SeeSettings, SeeWords, see_lists_group,
};
pub use temper_engine_domain_settings::startup::{Refused, refused};
pub use translate::{Config, LANDING_ATTEMPTS, LandingRules, forge_declaration, landing_stock};

/// Startup's secret-free decision (protocol/credentials.md, 2.2).
/// Runs are volatile; every surviving carried row is no longer in use.
#[must_use]
pub fn carried_at_start(number: u64) -> Request {
    assert!(number >= 1_u64 << 63_u32, "carried number space");
    Request::EraseCarried { number }
}

/// The forge's deployment subject for worker bases (temper/docs/design/domain/forge/warm-jobs.md, 7).
pub const BASES_SUBJECT: u64 = 1 << 55;

pub use temper_engine_domain_ways as ways;

/// The standing follow procedure and its owner-word refusals.
pub use route::forge_route::{ChangeBuildRefused, ChangeOrigin, FOLLOW_CODE, RunRed, prepared_change, reds_for_run};
pub use temper_engine_domain_forge::FollowRefusal;
/// A train's way of combining its member (domain/landing.md, 13.1).
pub use temper_engine_domain_forge_landing::Combine;
