//! The store's tasks record codecs (jig/docs/design/protocol/components.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current tasks family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/tasks-v13.schema");

#[rustfmt::skip]
#[path = "generated/tasks.rs"]
pub mod tasks_v13;

/// Sizing view for task rows admitted by the domain, not for reading or writing.
/// These lists share the inbox's slots and payload room (jig/docs/design/domain/tasks/messages.md, 2).
/// Charge each slot at the `InboxItem` maximum: it can hold any `Word` and its
/// holding. The empty lists still contribute their framing.
#[must_use]
pub const fn admitted_limits(limits: &tasks_v13::Limits) -> tasks_v13::Limits {
    tasks_v13::Limits { task_interests_unrecorded_answers: 0, task_interests_unrecorded_results: 0, ..*limits }
}
