//! The UI kit's browser stylesheet.
#![no_std]

/// The kit's stylesheet, `skein-ui.css`, which every bundle holds first and a
/// program printing pages beside it without a bundle copies (skein/docs/design/ui/web/README.md, 10).
#[expect(clippy::disallowed_macros, reason = "this crate exports its own stylesheet as embedded bytes")]
pub const STYLESHEET: &[u8] = include_bytes!("../skein-ui.css");
