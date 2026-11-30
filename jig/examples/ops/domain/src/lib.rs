//! Ops's reference root: copy its journal and routing shape, replace the
//! connector arms and the application's pure translations (domain/root.md).
//! The core decides admission, authority, ordering and restart. Each child
//! keeps its values; this root carries only their requested continuations.
//! Every write and output leaves through the journal.
//! Ops configures observed verdicts for a minute and brief gathering for thirty seconds;
//! tool inputs are bounded at 64 KiB and sixteen nesting levels.
//! The copying application replaces those values with its own limits.
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | open | admitted event | decision gathered | at most one commit |
//! | waiting | durable acknowledgement | outputs eligible | journal releases in order |
//! | open | backlog at the watermark | unchanged | input returned |
//! | waiting | failed commit | stopped | no later held output |
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;
mod admission;
mod assemble;
mod boundary;
mod client_documents;
mod domain;
mod limits;
mod link;
mod route;
mod store;
#[cfg(any(test, feature = "test-support"))]
mod test_support;
mod translate;
pub use admission::{Class, class, try_step};
pub use boundary::{
    CallBody, ClientDocument, ClientMissing, ClientSubject, Event, HostOutput, Output, Released, StagedCall, Store,
    Timer,
};
pub use domain::{Config, Domain, StartProblem, fire, release, step};
pub use limits::{ENVIRONMENT_CLOSE_GRACE, ENVIRONMENT_CLOSED_REASON, Limits, Policy, default_watermark};
pub use store::{Key, Range, Record, Write};
#[cfg(test)]
mod tests;
