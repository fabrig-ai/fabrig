//! The reference example (protocol/documentation.md, 3).
#![expect(clippy::disallowed_macros, reason = "the example's files are exported as static text")]

/// The instructions for applying the reference settings.
pub const README: &str = include_str!("../reference/README.md");
/// The reference's overlays over the stock.
pub const SETTINGS: &str = include_str!("../reference/settings.json");
/// The reference's agent and worker figures.
pub const ROOM: &str = include_str!("../reference/room.json");
/// The reference's landing rules.
pub const LANDING: &str = include_str!("../reference/landing.json");
/// The reference's project settings.
pub const PROJECT: &str = include_str!("../reference/project.json");
