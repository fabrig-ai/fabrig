//! The checkout's fixed git invocations (protocol/git.md).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(test, expect(clippy::manual_map, reason = "step code matches optional fields without closures"))]
extern crate alloc;

mod base;
mod boundary;
pub mod capped;
mod component;
pub mod contents;
pub mod copies;
pub mod documents;
mod files;
pub mod history;
pub mod invocation;
pub mod limits;
mod operation;
pub mod output;
pub mod overlay;
mod projection;
pub mod reds;
pub mod ring;
pub mod sequence;
mod snapshot;
pub mod staged;
mod store_lock;
#[doc(hidden)]
pub mod testing;
#[cfg(test)]
mod tests;
pub mod tree_merge;
mod tree_paths;
mod workspace_copy;

pub use boundary::{Event, Identity, Outputs, Request, Settings, Unusable, Version};
pub use component::Component;
pub use limits::{KERNEL_SUBMISSIONS, Limits, Unfit, check};
