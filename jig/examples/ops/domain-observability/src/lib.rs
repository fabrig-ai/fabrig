//! Ops's observability connector (examples.md, sections 3.1 and 5;
//! domain/connectors-facts.md, section 1, and domain/connectors-procedures.md, section 1, and domain/connectors.md, sections 7 and 9).
//!
//! The connector keeps current service facts, subscriptions, watch procedures,
//! staged silences and their durable outbox. It never knows the infrastructure
//! connector or the core. The root commits every `Save` or `Erase` before
//! releasing accompanying work, and restores records before live work.
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | facts stale | judge | waiting for read | wait, read facts |
//! | waiting | fresh facts | judged | verdict, changed |
//! | subscribed | alert from outside | subscribed | classified news |
//! | watch active | new wake batch | watch active | save, triage |
//! | silence staged | keep | outbox kept | save, make after commit |
//! | outbox kept | make | outbox sent | save, system apply after commit |
//! | outbox uncertain | lookup finds key | settled | erase, outcome |
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]

extern crate alloc;

mod watch_steps;
pub use watch_steps::{
    AssociationRefusal, Delegation, DelegationKind, TriageVerdict, WatchDecision, WatchMessage, message_capacity,
};
mod incidents;
pub use incidents::{AlertAccount, Incident, IncidentHealth, IncidentPoint, IncidentState};
mod client_documents;
pub use client_documents::{
    ClientDocument, ClientScope, ClientService, ClientSubject, DocumentMissing, document_bound,
};
mod boundary;
mod domain;
mod limits;
mod port;
mod translate;
mod triage;

pub use boundary::{
    Alert, Class, Classed, Effect, Entry, Event, Fact, Held, Key, LeadTemplate, LoadPoint, Now, Out, Outcome, Phase,
    Purpose, Read, Record, RecordKey, Request, Requirement, Resource, RestartStage, Service, SystemEvent,
    SystemRequest, Topic, TriageTemplate, Verdict, Watch, Window, Write, class,
};
pub use domain::{Domain, fire_system, next_deadline, step_system};
pub use limits::{Limits, Vocabulary, valid};
pub use port::{Requirements, alert_words, declaration, fire, health_words, step, triage_batch};
pub use triage::{Parameter, ResultField, ResultKind, Spec, WatchInput, WatchSpec, watch_messages, watch_spec};

#[cfg(test)]
mod tests;
