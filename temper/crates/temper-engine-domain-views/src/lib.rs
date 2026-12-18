//! The root’s read model for forge rows (temper/docs/design/client/forge/parts.md, 4;
//! temper/docs/design/client/forge/records.md, Where each row came from).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(test, expect(clippy::disallowed_macros, reason = "step tests use ordinary Rust assertions and fixtures"))]

extern crate alloc;

pub mod approvals;
pub mod changes_from;
pub mod closer;
pub mod copy;
pub mod copy_changes;
pub mod decided;
pub mod documents;
pub mod milestones;
pub mod parts;
pub mod task_lineage;

#[cfg(test)]
mod fuzzy {
    mod approval_people;
    mod doing;
}
