//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use std::{collections::BTreeMap, io, path::Path, process::Command};

use sha2::{Digest, Sha256};

use crate::snapshot::{Snapshot, Stored};

/// Repository-relative roots for released format fixtures.
pub const FORMATS: [&str; 3] = [
    "temper/crates/temper-config-shell/formats/",
    "temper/crates/temper-client-tools/formats/",
    "temper/crates/temper-protocol-temper-dir/formats/",
];

/// Repository-relative names and the exact bytes kept at each path.
pub type Files = BTreeMap<String, Vec<u8>>;

const SETTINGS_ROOT: &str = "temper/crates/temper-client-tools/formats/settings/";

/// One edit in an exception: a path relative to `settings/` and its SHA-256 digests.
pub struct FixtureEdit {
    pub path: &'static str,
    pub before: &'static str,
    /// `None` requires the path to be gone.
    pub after: Option<&'static str>,
}

/// The pre-release fold of settings format 2 into 1. Once landed, the base
/// no longer matches these before-digests (file-formats.status.md, Departs 7).
pub const SETTINGS_FOLD: &[FixtureEdit] = &[
    FixtureEdit {
        path: "1/sets.json",
        before: "6e63fe0d37df3e2b2a6f998cf42e353d92482237078259c1fa5239e0545f03b1",
        after: Some("bca779c2a7261227640218b0fad9e77213f6235c8d5c83d4cef80ade43056569"),
    },
    FixtureEdit {
        path: "2/edits-and-overlays.json",
        before: "8e7fe71466dae28499f5b5f0b207d1bbb68957d2eed79e03d2c096f334cd0439",
        after: None,
    },
    FixtureEdit {
        path: "2/sets.json",
        before: "1cecd3027fd539c945ad2d6063c2ea3de8093385ab444d6865bc2943dc584c87",
        after: None,
    },
];

/// The pre-release rewrite of the follow fixture (`producer` to `way`),
/// decided by the owner on 2026-12-03 (file-formats.status.md, Departs 7).
pub const FOLLOW_WAY_REWRITE: &[FixtureEdit] = &[FixtureEdit {
    path: "1/sets.json",
    before: "bca779c2a7261227640218b0fad9e77213f6235c8d5c83d4cef80ade43056569",
    after: Some("f2752660f4aef9e2add4508d3276eca3c3f963e4230e6fa4ace1dc26b74da1f3"),
}];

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

fn has_digest(bytes: &[u8], digest: &str) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == digest
}

fn matches_exception(base: &Files, tree: &Files, edits: &[FixtureEdit]) -> bool {
    edits.iter().all(|edit| {
        let path = format!("{SETTINGS_ROOT}{}", edit.path);
        base.get(&path).is_some_and(|bytes| has_digest(bytes, edit.before))
            && match (edit.after, tree.get(&path)) {
                (Some(digest), Some(bytes)) => has_digest(bytes, digest),
                (None, None) => true,
                (Some(_), None) | (None, Some(_)) => false,
            }
    })
}

/// Find any released fixture whose bytes or path did not survive, except
/// edits in a named exception matched in full against the base and the tree.
#[must_use]
pub fn check(base: &Files, tree: &Files, exceptions: &[&[FixtureEdit]]) -> Vec<String> {
    let exempt: Vec<_> = exceptions
        .iter()
        .filter(|edits| matches_exception(base, tree, edits))
        .flat_map(|edits| edits.iter().map(|edit| edit.path))
        .collect();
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
        if path.strip_prefix(SETTINGS_ROOT).is_some_and(|name| exempt.contains(&name)) {
            continue;
        }
        failures.push(format!("{path}: {change} since its release; a format's fixtures are never edited"));
    }
    failures
}
