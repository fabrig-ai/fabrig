//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use std::{collections::BTreeMap, path::Path, process::Command};

/// Repository-relative roots for released format fixtures.
pub const FORMATS: [&str; 3] = [
    "temper/crates/temper-config-shell/formats/",
    "temper/crates/temper-client-tools/formats/",
    "temper/crates/temper-protocol-temper-dir/formats/",
];

/// Repository-relative names and the exact bytes kept at each path.
pub type Files = BTreeMap<String, Vec<u8>>;

/// Run Git at `root` and return its stdout unchanged.
///
/// # Errors
/// Returns a diagnostic if Git cannot start or exits unsuccessfully.
pub fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|why| format!("git {}: {why}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!("git {}: {}: {}", args.join(" "), output.status, String::from_utf8_lossy(&output.stderr)));
    }
    Ok(output.stdout)
}

/// Choose the gate's landing base, or the local base for a history check.
///
/// With `prefer_merge_head`, use a local merge destination before falling
/// back to the merge base with origin/main, or HEAD without origin/main.
#[must_use]
pub fn history_base(root: &Path, prefer_merge_head: bool, check: &str) -> String {
    if let Some(commit) = crate::gate_landing_base() {
        return commit;
    }
    let args = if prefer_merge_head && git(root, &["rev-parse", "--verify", "MERGE_HEAD^{commit}"]).is_ok() {
        vec!["rev-parse", "MERGE_HEAD"]
    } else if git(root, &["rev-parse", "--verify", "origin/main^{commit}"]).is_ok() {
        vec!["merge-base", "HEAD", "origin/main"]
    } else {
        vec!["rev-parse", "HEAD"]
    };
    let reference = String::from_utf8(git(root, &args).expect("read the landed base")).expect("git's base is UTF-8");
    let reference = reference.trim().to_owned();
    eprintln!("{check} base: {reference} (git {})", args.join(" "));
    reference
}

/// Find any released fixture whose bytes or path did not survive.
#[must_use]
pub fn check(base: &Files, tree: &Files) -> Vec<String> {
    let mut failures = Vec::new();
    for (path, bytes) in base {
        if !FORMATS.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        let change = match tree.get(path) {
            Some(current) if current == bytes => continue,
            Some(_) => "changed",
            None => "removed",
        };
        failures.push(format!("{path}: {change} since its release; a format's fixtures are never edited"));
    }
    failures
}
