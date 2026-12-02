//! Ops's infrastructure connector (examples.md, section 3.2;
//! domain/connectors.md, section 3, and domain/connectors-effects.md, section 1, and domain/connectors-procedures.md, section 1, and domain/connectors.md, section 11).
//!
//! It keeps the resources tasks rely on, fresh service and environment facts,
//! level-triggered procedures, proposed payloads and durable outbox entries. The root
//! commits every record before releasing an effect. A keyed restart can be
//! recovered by operation ID; a backend with no IDs holds an uncertain task.
//! A proposal grants no permission: describe stages it for the core again,
//! keep creates its outbox only after acceptance, and drop erases its payload.
//! Scale reads replicas before deciding a conditional effect; the core checks
//! observability's observed load requirement (examples.md, section 3.3).
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | named | fact changes by another hand | named | drift |
//! | procedure active | missing condition | waiting | fresh read |
//! | procedure active | action needed | effect outstanding | save, effect |
//! | effect outstanding | made | waiting for condition | save, wait |
//! | waiting for condition | condition met | finished | erase, finish |
//! | effect staged | proposed | proposal kept | save proposal, no effect |
//! | proposal kept | described and accepted | outbox kept | save outbox, make after commit |
//! | scale active | step | reading facts | save, fresh replica read |
//! | scale reading | service fact | facts ready | save, changed |
//! | effect kept | journal release | effect sent | save, apply after commit |
//! | effect uncertain | lookup or deadline | settled, retry or held | outcome, save |
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]

extern crate alloc;

mod application;
pub use application::{ApplicationOutcome, ApplicationRequest, EnvironmentEnd};
mod drift_accounts;
pub use drift_accounts::{DriftAccount, DriftKind};
mod client_documents;
mod client_marks;
pub use client_documents::{
    ClientDescription, ClientDocument, ClientEnvironment, ClientPool, ClientResource, ClientScope, ClientSubject,
    DocumentMissing, ResourceFact, document_bound,
};
mod boundary;
mod domain;
mod limits;
mod port;
mod spec;
mod translate;

pub use boundary::{
    Added, Admission, ApplyResult, Backend, CloseOutcome, Description, Effect, Entry, Environment, EnvironmentFact,
    Event, Form, Held, Hold, Key, Looked, Named, Now, Out, Outcome, PROVISION_CODE, Party, Phase, Pool, Procedure,
    ProcedurePhase, ProcedureSignal, ProcedureState, Purpose, Record, RecordKey, Recovery, Request, Resource,
    ResourceRole, RestartStage, Service, ServiceFact, StepDecision, SystemEvent, SystemRequest, TEAR_DOWN_CODE, Write,
    class,
};
pub use domain::{Domain, fire_system, next_deadline, procedure_outcome, step_system};
pub use limits::{Limits, Vocabulary, valid};
pub use port::{declaration, fire, step};
pub use spec::{EffectKind, Executor, Holding, Kind, Parameter, Spec, effect_kinds, hold_kinds, holdings, procedure};

#[cfg(test)]
mod tests;
