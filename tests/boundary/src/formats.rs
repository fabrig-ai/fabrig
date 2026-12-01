//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use std::{collections::BTreeMap, io, path::Path, process::Command};

use crate::snapshot::{Snapshot, Stored};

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

fn read_fixture<'a>(snapshot: &'a Snapshot, name: &str) -> Result<Option<&'a [u8]>, &'a io::Error> {
    let mut path = std::path::PathBuf::new();
    let mut parts = Path::new(name).components().peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let ancestor = parts.peek().is_some();
        match snapshot.stored(&path) {
            Ok(Stored::File(bytes) | Stored::Symlink(bytes)) => return Ok((!ancestor).then_some(bytes)),
            Ok(Stored::Other) if ancestor && snapshot.stored_is_directory(&path)? => (),
            Ok(Stored::Other) => return Ok(None),
            Err(why)
                if why.kind() == io::ErrorKind::NotFound
                    || (ancestor && snapshot.stored_is_directory(&path).is_ok_and(|dir| !dir)) =>
            {
                // An ancestor that is not a directory breaks the landed path,
                // even if its own contents or link text cannot be read.
                return Ok(None);
            }
            Err(why) => return Err(why),
        }
    }
    Ok(None)
}

/// Read the current side of the check. Only landed paths need reading; additions are unrestricted.
///
/// # Panics
/// Panics if a fixture other than a removed path cannot be read.
#[must_use]
pub fn current(snapshot: &Snapshot, base: &Files) -> Files {
    base.keys()
        .filter_map(|path| {
            read_fixture(snapshot, path)
                .unwrap_or_else(|why| panic!("{path}: read current fixture: {why}"))
                .map(|bytes| (path.clone(), bytes.to_vec()))
        })
        .collect()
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
