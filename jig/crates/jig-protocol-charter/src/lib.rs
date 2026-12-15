//! Translation of a core-owned charter into Smith's run vocabulary
//! (domain/hosts/charters.md). The application's root supplies its
//! tools, endpoints, deployment and bounds. This crate owns jig's contract text ceiling,
//! required checks and the application of core-decided workspace tool grants.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

use smith_charter::Record;

#[rustfmt::skip]
mod generated {
    pub mod channel {
        include!("generated/channel.rs");
    }
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "generated translations borrow all domain values (data/codec/maps.md, 4.1)")]
    pub mod charter {
        include!("generated/charter.rs");
    }
}

mod assignment;
mod boundary;
mod call;
mod charter;
mod encode;
mod hosted;
mod identity;
mod result;
mod room;
#[cfg(test)]
mod tests;

pub use assignment::{CONTRACT_CHECKS_MUST_PASS, CONTRACT_TEXT_MAX, WAIT_GRANTED, assignment};
pub use boundary::{
    Budget, ChangeRule, Charter, Contract, Conventions, FieldRule, ItemRule, Items, Llm, Model, Prices, Reserve,
    Section, Speed, TextRule, Tool, ToolEffect, VerdictRule, WorkspaceTools,
};
pub use call::{CallKey, call_key, call_name};
pub use charter::{add_optional_finish_field, charter, given_model};
pub use encode::{EndpointName, encode, encode_llm};
pub use hosted::{RootParts, hosted, message, now_title};
pub use identity::run_identity;
pub use result::{Field, RunResult, Unreadable, result};
pub use room::{Room, Unfit};
pub use smith_domain_run::Mode;

/// The encoding ceilings already owned by this kit (protocol/channel/owners.md, 1.1).
#[must_use]
pub const fn limits() -> smith_charter::v5::Limits {
    smith_charter::v5::CEILINGS
}

/// The encoded bound of one standalone `Llm` at the charter ceilings (jig/docs/design/protocol/channel/README.md, 10).
#[must_use]
pub fn model_record_bound() -> Option<u64> {
    smith_charter::Llm::encoded_bound(&limits())
}
