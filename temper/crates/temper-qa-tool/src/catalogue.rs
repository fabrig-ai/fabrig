//! The setup catalogue on disk and at a kept build's commit (qa/kinds.md, 7).
use crate::{Refusal, faces::GitFace};
use std::path::{Path, PathBuf};

/// The catalogue's path from the repository root.
pub const SETUPS: &str = "temper/crates/temper-qa-tool/setups";

/// The directory of a setup shipped in this package.
#[must_use]
pub fn setup(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("setups").join(name)
}

/// The turn-landing setup's landing settings for restored-read tests.
pub const TURN_LANDING_SETTINGS: &[u8] = include_bytes!("../setups/turn-landing/files/landing.json");

pub(crate) fn at_commit(git: &mut impl GitFace, commit: &str) -> Result<&'static str, Refusal> {
    let (parent, name) = SETUPS.rsplit_once('/').expect("catalogue has a parent");
    if git.entries(commit, parent)?.iter().any(|entry| entry.directory && entry.name == name) {
        Ok(SETUPS)
    } else {
        // Remove the fallback once no kept build predates the move (qa/kinds.md, 7).
        Ok("temper/docs/development/qa/setups")
    }
}
