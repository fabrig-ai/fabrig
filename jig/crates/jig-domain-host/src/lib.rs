//! Jig's host (domain/hosts/README.md, sections 4 to 5 and domain/hosts/hub.md) keeps the lifecycle of runs
//! on the slots of a worker or an engine. It admits assignments, asks an
//! optional application workspace to prepare and serve deliveries, supervises
//! an agent capability, and answers after both have settled. It keeps turns
//! and answers until the core acknowledges them. The worker's root translates
//! between the hub and its workspace and agent capabilities. Every host reaches
//! the engine by its hosts' port; the engine's own slots are a worker in its process
//! (jig/docs/design/domain/engine/vocabulary.md, 2.7; jig/docs/design/domain/hosts/README.md, 3).
//! The agent may be a process or an inline agent, and the host does not distinguish them.
//! The same slots host jobs through the root's job capability (jig/docs/design/domain/hosts/hub.md, 9),
//! without an agent or a save.
//! The run lifecycle arms no timers; its callers bound each wait. The source
//! machine owns periodic checks, driven by its parent through `next_deadline`
//! and `resume`. Facts are best effort and never govern a decision.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod activity;
mod answers;
mod asks;
mod assignment;
mod boundary;
mod call;
mod domain;
mod facts;
mod hosted;
mod jobs;
mod limits;
mod live;
mod output;
mod refusals;
pub mod sources;
#[cfg(test)]
mod tests;
mod turns;

pub use boundary::{
    Ask, CallAnswer, Delivery, Event, Finish, FromAgent, FromJob, JobEnd, Request, Start, ToAgent, ToJob, Undecoded,
};
pub use domain::{Hub, fire_sources, resume, resume_runs, sources_due, step};
pub use facts::Fact;
pub use limits::{Limits, valid_hub};

pub use jig_domain_link::{
    AgentActivity, AgentFailure, AnsweredCall, AskAnswer, Assignment, Bound, DeliveryOutcome, Ending, Exceeded,
    Failure, Invalid, JobAssignment, JobEnding, JobFailure, JobInvalid, JobRefusal, LinkDown, LinkUp, LiveAsk,
    LiveKind, MessageRefusal, Mismatch, ModelAnswer, ModelEvidence, ModelFailure, ModelFailureKind, Piece, Preparation,
    Reason, Refusal, Refused, Relayed, RunAnswer, RunAssignment, RunFailure, SettledAnswer, StartCause, StartMessage,
    Turn, Work, Workspace,
};

use jig_domain_link::{
    Bounds, Form, Grant, Hello, Hosting, JobBound, JobKind, Login, LoginState, Phase, SignOutResult, SourceFailure,
    SourceName,
};

#[cfg(test)]
use jig_domain_link::{CountKind, Scheme, valid_program_endpoints};
