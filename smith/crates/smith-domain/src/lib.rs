//! The agent root (smith/docs/design/domain/run.md, section 2, and smith/docs/design/domain/run-start.md, section 1, and smith/docs/design/domain/run.md, section 9;
//! skein/docs/foundation/programming-model.md, sections 4.4 and 4.5). It owns the run and session
//! children, opaque credential names and validity, conversation bindings,
//! tool tickets, deferred handoffs, uncapped facts and bounded content.
//! Bounded Start contexts retain the original reply rights and optional history;
//! single-use concrete Turn handoffs own records crossing the sibling seam
//! (smith/docs/design/domain/run.md, section 12).
//!
//! [`step`], [`fire`] and [`resume`] accept typed host, provider and IO events
//! with injected clocks and seed. They emit owned [`Request`] values into an
//! uncapped queue; internal handoffs drain completely through uncapped queues.
//! The caller returns each request's one typed terminal. Iteration-end
//! reclamation follows output delivery.
//! The root translates run conversations into sessions; siblings share no
//! state or vocabulary, and tools remain beneath sessions.
//!
//! The `host_run` fields carry opaque logical run identities supplied by the host.
//! A host process or byte protocol is not required
//! to call this typed domain. The domain never knows credential secrets,
//! authentication, channel bytes, forge state, CI, posting or merge policy.
//! IO owns confined paths and process effects; the host owns delivery.
//! Native facts accumulate without a cap until the owner drains them.
//! Owned content observations are separately drained or discarded by the caller.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(
    clippy::manual_map,
    reason = "closures are out of step code (programming-model.md 10.3), so an Option is mapped by a match"
)]

extern crate alloc;

mod background;
mod boundary;
mod config;
mod domain;
mod facts;
mod flow;

mod feedback;
#[cfg(test)]
mod fixture;
mod limits;
pub mod llm;
mod operation;
mod peer;
mod resuming;
mod route;
#[cfg(test)]
mod tests;
mod translate;
#[cfg(test)]
mod translation_tests;
mod usage;
mod waking;
pub use usage::{UsageState, UsageWindow};

pub use boundary::{
    Answered, AnsweredCall, Below, Event, Grant, GrantName, Lower, Operation, ProgramBackground, Request, Start, Window,
};
pub use config::{Config, EndpointLimits, Program};
pub use domain::{Domain, fire, resume, step};
pub use domain::{Flight as InspectionFlight, IssuedCompletion as InspectionCompletion};
pub use facts::{Content, Fact, Opening};

pub use feedback::{Feedback, FeedbackRefusal, feedback, feedback_bound};
pub use limits::{Limits, max_turn_bytes, valid};
// The payloads are the children's: a parent may use its children's types.
pub use smith_domain_run as run;
pub use smith_domain_session as session;
pub use smith_domain_tools as tools;

// Concrete history names belong to session; the root parent may name child records.
pub use smith_domain_session::record::{Transcript, Turn};
