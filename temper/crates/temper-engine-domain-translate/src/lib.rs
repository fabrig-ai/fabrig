//! The engine's typed host and forge boundary translations (temper/docs/design/domain/routing.md, 2).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
mod adoption;
pub use adoption::adoption_refusal_words;
mod tools;
pub use tools::*;
mod shape;
pub use shape::{call_needs_input, checked_call, is_core_read, tool_kind};
mod inbox;
pub use inbox::{CHANGE_RESULT_ENVELOPE_BYTES, inbox_sender, inbox_words, message};
mod resources;
pub use resources::*;
mod holdings;
pub use holdings::{CHANGE_CODE, COPY_SYMBOL, GOAL_BRANCH_SYMBOL, GOAL_CLOSER_CODE, Holdings, copy_home, in_subtree};
mod goals;
pub use goals::{goal_authority, repair_goal_spec, repair_goal_template, stamp_repair};
mod parameters;
pub use parameters::*;
pub mod calls;
pub mod change_delegate;
pub mod change_llm;
pub mod change_plan;
pub mod change_relay;
pub mod configuration;
pub mod copy_decisions;
pub mod copy_marks;
pub mod copy_news;
pub mod document;
pub mod forge_people;
pub mod landing_policy;
pub mod landing_result;
pub mod members;
pub mod offered_goals;
pub mod prepare;
pub mod project_settings;
pub mod project_ways;
pub mod push;
pub mod remember;
pub mod resource_hold_words;
#[cfg(test)]
mod tests;
pub mod tier_words;
pub mod workspaces;

fn append(out: &mut skein_lib::List<u8>, bytes: &[u8]) {
    for byte in bytes {
        if out.room() > 0 {
            out.push(*byte).expect("checked message room");
        }
    }
}
