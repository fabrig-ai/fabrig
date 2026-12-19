//! Work recipes, and a branch's path and stock ways.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod path;
mod resolving;
#[cfg(test)]
mod tests;
mod ways;
mod words;
pub mod work;

pub use path::cards::{model_fact, role_card};
pub use path::*;
pub use resolving::{
    ChangeResolving, CharterNames, RECIPE_CHANGE, RECIPE_DOING, RECIPE_LLM, RECIPE_OFFERS, Resolved, Resolving,
    Unresolved, WORK_CLASSES, WORK_LANDING, WorkDeadline, WorkValues, capture_delegate_exit, capture_landing_exit,
    landing_offer_prompt, loosens, resolve, resolve_chat,
};
pub use ways::*;
pub use words::{asked_room, can, chat_can, cut_on_word, first_sentence, instruction_line, line_from_asked, role_who};
