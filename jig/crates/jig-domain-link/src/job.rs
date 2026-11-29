//! Job assignments and answers (jig/docs/design/domain/hosts/hub.md, 9).
use crate::{DeliveryOutcome, Grant, JobKind, Preparation, Reason, Work, Workspace};
use alloc::boxed::Box;
use skein_lib::{Duration, Token};

/// What the core gives the host for one job (jig/docs/design/domain/hosts/hub.md, 9).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct JobAssignment {
    /// The engine's names for the job task and this attempt at it.
    pub run: Token,
    pub attempt: Token,
    pub kind: JobKind,
    /// The application's bytes, carried and never read.
    pub spec: Box<[u8]>,
    pub deadline: Duration,
    /// Nothing when the job has no workspace items.
    pub workspace: Option<Workspace>,
    /// The application's credentials its workspace needs: `Form::Application` only.
    pub grants: Box<[Grant]>,
}

/// How a hosted job ended, as the hub answers it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum JobEnding {
    Refused(JobRefusal),
    Finished { result: Box<[u8]>, work: Work },
    Failed { failure: JobFailure, detail: Box<[u8]>, work: Work },
}

/// Why a hosted job failed (jig/docs/design/domain/hosts/hub.md, 9): what the engine acts on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobFailure {
    /// Its workspace could not be prepared.
    Unprepared(Preparation),
    /// It ended and said it failed.
    Failed,
    /// Its deadline passed: it was stopped and its processes killed.
    Deadline,
    /// Its result holds more bytes than its kind's bound.
    Result,
    /// Its processes could not be started, or ended without its capability's word.
    Unstarted,
    /// What it made was not delivered: `Stale`, `Refused` or `Failed`, as the workspace said.
    Undelivered(DeliveryOutcome),
    Cancelled(Reason),
}

/// Why a job's assignment was refused at the entrance; a run's `Refusal` is unchanged.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum JobRefusal {
    /// The engine could not translate this job for this channel.
    Untranslated(Box<[u8]>),
    /// As a run's `Refusal::Busy`.
    Busy,
    Invalid(JobInvalid),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum JobInvalid {
    /// A kind this host does not run.
    Kind,
    /// More spec bytes than its kind's bound.
    Spec,
    /// A deadline longer than its kind's bound.
    Deadline,
    /// Its grants are not the application's, or more than the limits allow.
    Grants,
    /// The job capability refused its start; its words are for operators.
    Start { why: Box<[u8]> },
}
