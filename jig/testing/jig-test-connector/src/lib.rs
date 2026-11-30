#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
//! A configurable application connector for jig's worlds (domain/connectors.md).
//!
//! The connector keeps adopted roles, live task names, pool and system facts,
//! topic subscriptions, procedure state and an effect outbox. It knows
//! neither the root nor any other connector. The
//! root translates its own vocabulary into the core's and commits each
//! [`Request::Save`] or [`Request::Erase`] with the decision that caused it.
//! Output carriers are uncapped. At restart, the root restores records before
//! allowing system hints or task work.
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | unadopted | adopt | adopted | save, adopted |
//! | task absent | names | task live | save, named |
//! | task live | unnamed | task absent | erase |
//! | unsubscribed | subscribe | subscribed | save |
//! | subscribed | unsubscribe | unsubscribed | erase |
//! | pool known | system pool change | pool known | save, slots, drift |
//! | subscribed | system news | subscribed | classified news |
//! | fact stale | judge | awaiting read | wait, system read |
//! | awaiting read | fresh fact | verdict reached | changed, verdict |
//! | procedure active | step | awaiting outcome | save, checked decision |
//! | section staged | cut | smaller section | ready size |
//! | value staged | handover or drop | value absent | one transfer or none |
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod application;
mod client_documents;
mod client_marks;
pub use client_documents::{
    ClientCursor, ClientDocument, ClientResource, ClientScope, ClientSubject, ClientWindow, DiagnosticAvailability,
    DocumentMissing, document_bound,
};
pub mod application_core;
pub use application::{
    ApplicationCoreAnswer, ApplicationObject, ApplicationOutcome, ApplicationRelease, ApplicationRequest,
};
mod application_facts;
mod boundary;
mod domain;
mod limits;
mod outbox;
pub mod parts;
mod port;
mod steps;
pub use port::{Out, fire, resume, step};
pub use steps::procedure_input;
mod procedures;
mod requirements;
mod settings;
pub use settings::{RestoredEdit, RestoredItem, SettingDefault, SettingEdit, SettingItem, SettingJudged, SettingsKind};
mod values;

pub use boundary::{
    Added, Adoption, ApplyResult, Attempt, Class, Classed, Config, Description, Effect, EffectPhase, Event, Fact, Form,
    Hold, HoldMode, Item, Key, KindSpec, Looked, Named, Origin, OutboxEntry, Outcome, Path, PoolSpec, ProcedureAction,
    ProcedureResult, ProcedureSignal, ProcedureSpec, ProcedureState, Purpose, Read, Record, RecordKey, Recovery,
    Request, RequirementSpec, ResourceRole, ResourceSpec, RestartStep, RestoreRow, StepDecision, StepRejected,
    StepWait, SystemEvent, SystemRequest, TopicSpec, Verdict, split,
};
pub use domain::{Domain, OUTPUTS_BOUND, closing_ready, fire_system, next_deadline, restart_ready, step_system};
pub use limits::{Limits, valid};

#[cfg(test)]
mod tests;
