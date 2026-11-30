//! The store's families record codecs (jig/docs/design/protocol/components.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current accounts family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const ACCOUNTS_SCHEMA: &str = include_str!("../schema/accounts-v2.schema");

/// The current component family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const COMPONENT_SCHEMA: &str = include_str!("../schema/component-v3.schema");

/// The current notes family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const NOTES_SCHEMA: &str = include_str!("../schema/notes-v1.schema");

/// The current openings family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const OPENINGS_SCHEMA: &str = include_str!("../schema/openings-v3.schema");

/// The current registry family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const REGISTRY_SCHEMA: &str = include_str!("../schema/registry-v1.schema");

/// The current secrets family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const SECRETS_SCHEMA: &str = include_str!("../schema/secrets-v1.schema");

#[rustfmt::skip]
#[path = "generated/accounts.rs"]
pub mod accounts_v2;

#[rustfmt::skip]
#[path = "generated/component.rs"]
pub mod component_v3;

#[rustfmt::skip]
#[path = "generated/notes.rs"]
pub mod notes_v1;

#[rustfmt::skip]
#[path = "generated/secrets.rs"]
pub mod secrets_v1;

#[rustfmt::skip]
#[path = "generated/openings.rs"]
pub mod openings_v3;

#[rustfmt::skip]
#[path = "generated/registry.rs"]
pub mod registry_v1;
