//! The worker's job capability (temper/docs/design/domain/worker/jobs.md):
//! a project's command runs in its job's directory with the arguments and
//! environment of temper/docs/design/protocol/tooling.md, 2. An empty command
//! for kind 1 runs temper's own prepare, without a process (temper/docs/design/domain/worker/jobs.md).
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
#[cfg(test)]
mod tests;

pub use boundary::{Conflict, End, Event, Exit, Fallback, Hooks, Kind, Request, Spec};
pub use domain::Domain;
pub use domain::step;
pub use limits::{Invalid, Limits, valid};
pub use temper_protocol_hooks as hooks;
pub use temper_protocol_hooks::{
    CONFIG, CONFIG_BYTES, Fault, Times, cut_text, hook_failure, hook_path, tail_after_line, times,
};

/// The finish check's job kind and repository-relative path (temper/docs/design/domain/copies/offers.md, 4).
pub const FINISH_KIND: jig_domain_link::JobKind = jig_domain_link::JobKind(5);
pub const FINISH_HOOK: &[u8] = b".temper/hooks/finish";
