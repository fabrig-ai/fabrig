//! The setup catalogue on disk and at a kept build's commit (qa/kinds.md, 7).
use crate::{Refusal, faces::GitFace, refused};
use std::path::{Path, PathBuf};

/// The catalogue's path from the repository root.
pub const SETUPS: &str = "temper/crates/temper-qa-tool/setups";

/// Find a setup directory under the caller's repository root.
pub fn setup(root: &Path, name: &str) -> Result<PathBuf, Refusal> {
    let directory = root.join(SETUPS).join(name);
    if directory.is_dir() {
        Ok(directory)
    } else {
        Err(refused(format!("setup {name}: {} is not a directory", directory.display())))
    }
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
