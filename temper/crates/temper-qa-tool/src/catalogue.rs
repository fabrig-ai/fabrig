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

/// The files committed to Hello's main in the turn-landing and restored-read setups.
pub const TURN_LANDING_FILES: &[(&[u8], &[u8])] = &[
    (b".temper/landing.toml", include_bytes!("../setups/turn-landing/files/.temper/landing.toml")),
    (b".temper/ci.toml", include_bytes!("../setups/turn-landing/files/.temper/ci.toml")),
    (b".forgejo/workflows/gate.yml", include_bytes!("../setups/turn-landing/files/.forgejo/workflows/gate.yml")),
];

pub(crate) fn at_commit(git: &mut impl GitFace, commit: &str) -> Result<&'static str, Refusal> {
    let (parent, name) = SETUPS.rsplit_once('/').expect("catalogue has a parent");
    if git.entries(commit, parent)?.iter().any(|entry| entry.directory && entry.name == name) {
        Ok(SETUPS)
    } else {
        // Remove the fallback once no kept build predates the move (qa/kinds.md, 7).
        Ok("temper/docs/development/qa/setups")
    }
}
