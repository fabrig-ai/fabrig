//! Workspace items and what a run left, shared by temper's engine and worker.
//!
//! Save and resume values have distinct owners:
//! - [`Repository::save`] is an optional [`SaveDestination`], the branch bytes
//!   for saving this task's work in that repository.
//! - Jig's `jig_domain_link::RunAssignment::save` is the hub's terminal-save
//!   request: whether unfinished workspace work must be saved before release.
//! - Smith's `smith_domain_run::charter::Charter::resume` selects the supplied
//!   conversation history rather than a fresh conversation.
//! - Smith's `smith_domain_run::charter::Grants::save` grants main the unchecked
//!   `save` tool. It requires the delivery grant and does not request a save at
//!   the end of the run.
//! - The engine reduces [`Work`] to evidence, including the saved-start tags
//!   in its `Parts::saved`. Its `Assignment::saved` names repositories to
//!   start at their saved-work branches. These tags are engine inputs, not
//!   workspace items or conversation history.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod answer;
mod files;
mod push;
mod workspace;

pub use answer::{Landed, Landing, Missing, Preparation, Replayed, SavedRepository, Work};
pub use files::{FilesItem, HandBounds, Unhand, Unhanded, WaitingFile};
pub use push::{PushDiagnostic, PushFailure, PushReason};
pub use workspace::{
    Access, CheckoutAddress, DocumentsItem, GitAddress, Repository, SaveDestination, Start, Target, Workspace,
};
