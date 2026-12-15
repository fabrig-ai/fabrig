//! A task's LLM choice as a party names it, mirroring the tasks child's (domain/tasks/README.md, 3):
//! models and efforts by index in configuration's order. The root checks the choice when it
//! makes or amends the task; this child only keeps it with the request.
use core::mem::size_of;
pub use jig_domain_contract::ops::party::{
    AccountMoveWhy, AccountWhy, LlmChoice, LlmLater, LlmWhy, ModelEffort, SignInRedirectWhy,
};
use skein_lib::length::len_u64;

/// The most sub-agent models one choice names, the tasks child's `MODELS`.
pub const MODELS: u32 = 64;

/// Checked deep-byte size of an optional choice: both choices' sub-agents.
#[must_use]
pub fn llm_bytes(choice: Option<&LlmChoice>) -> Option<u64> {
    let Some(choice) = choice else {
        return Some(0);
    };
    let later = match &choice.later {
        Some(later) => len_u64(later.subagents.as_deref().unwrap_or_default().len()),
        None => 0,
    };
    len_u64(choice.subagents.as_deref().unwrap_or_default().len())
        .checked_add(later)?
        .checked_mul(u64::try_from(size_of::<ModelEffort>()).ok()?)
}

/// Whether an optional choice has the shape a request keeps.
pub(crate) fn valid(choice: Option<&LlmChoice>) -> bool {
    let Some(choice) = choice else {
        return true;
    };
    let bound = skein_lib::length::usize_of(MODELS);
    choice.subagents.as_deref().unwrap_or_default().len() <= bound
        && match &choice.later {
            Some(later) => later.subagents.as_deref().unwrap_or_default().len() <= bound,
            None => true,
        }
}
