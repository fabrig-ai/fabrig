//! The worker's job capability (temper/docs/design/domain/worker/jobs.md):
//! a project's command runs in its job's directory with the arguments and
//! environment of temper/docs/design/protocol/tooling.md, 2. An empty command
//! for kind 1 or 5 runs temper's own job, without a project process.
//!
//! Sans-io: the parent routes file and process requests to the protocol
//! layer. A process deadline is data; the protocol layer kills the process
//! group when it passes. An ending precedes the terminal `Gone`, which waits
//! for every process and any result read. The parent handles delivery.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod boundary;
mod domain;
#[cfg(test)]
mod fuzzy;
mod limits;
mod output;
#[cfg(test)]
mod tests;

pub use boundary::{Conflict, End, Event, Exit, Hooks, Kind, Request, Spec};
pub use domain::Domain;
pub use domain::step;

/// The prepared landing's head, built by the worker (temper/docs/design/domain/worker/jobs.md, 2).
pub const HEAD_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(6);
/// The write job (temper/docs/design/domain/worker/jobs.md, 2).
pub const WRITE_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(7);
/// The standalone publish ways job (temper/docs/design/domain/worker/jobs.md, 1).
pub const PUBLISH_WAYS_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(8);
/// The flake trial job (temper/docs/design/domain/worker/jobs.md, 2).
pub const TRIAL_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(9);
pub use limits::{Invalid, Limits, valid};
pub use output::{JobOutput, OutputBounds};
pub use temper_protocol_hooks as hooks;
pub use temper_protocol_hooks::{
    CONFIG, CONFIG_BYTES, Fault, Times, cut_text, hook_failure, hook_label, hook_path, tail_after_line, times,
};

/// The finish check's job kind and repository-relative path (temper/docs/design/domain/copies/offers.md, 4).
pub const FINISH_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(5);
/// The leased direct landing job (temper/docs/design/domain/worker/jobs.md, kind 10).
pub const LAND_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(10);
/// The base-warming job (temper/docs/design/domain/worker/jobs.md, kind 11).
pub const WARM_KIND: u32 = 11;
pub const FINISH_HOOK: &[u8] = b".temper/hooks/finish";
