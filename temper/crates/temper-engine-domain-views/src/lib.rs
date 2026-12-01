//! The root’s read model for forge rows (temper/docs/design/client/forge/parts.md, 4;
//! temper/docs/design/client/forge/records.md, Where each row came from).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod approvals;
pub mod changes_from;
pub mod closer;
pub mod copy;
pub mod decided;
pub mod documents;
pub mod milestones;
pub mod parts;
pub mod status;
mod task_lineage;
pub use task_lineage::public_goal;

#[cfg(test)]
mod fuzzy {
    mod approval_people;
}
