//! Only the kits can record checks (`skein/docs/design/testing/checks.md`, 1).

use std::{collections::BTreeSet, path::Path};

use syn::visit::{self, Visit};

use crate::{
    identifier_line, rust_paths,
    snapshot::{Snapshot, Stored},
};

#[derive(Default)]
struct Tests {
    declares_test: bool,
}

impl<'ast> Visit<'ast> for Tests {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.declares_test |= item.attrs.iter().any(|attribute| attribute.path().is_ident("test"));
        visit::visit_item_fn(self, item);
    }
}

/// The first line naming the check counter crate in Rust tokens.
#[must_use]
pub fn reference_line(source: &str) -> Option<usize> {
    source.contains("skein_checks").then(|| identifier_line(source, "skein_checks")).flatten()
}

/// Report an unlisted reference or a counter-using kit file that declares a test.
#[must_use]
pub fn finding(path: &str, line: usize, source: &str, listed: bool) -> Option<String> {
    if !listed {
        return Some(format!("{path}:{line}: only listed kit files may use skein_checks"));
    }
    let syntax = syn::parse_file(source).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut tests = Tests::default();
    tests.visit_file(&syntax);
    tests.declares_test.then(|| format!("{path}:{line}: a kit file that counts cannot also declare a test"))
}

/// Check the tracked sources against the list of kit files allowed to record checks.
#[must_use]
pub fn findings(snapshot: &Snapshot, kit_files: &str) -> Vec<String> {
    try_findings(snapshot, kit_files).unwrap_or_else(|error| panic!("{error}"))
}

/// Check the tracked sources, returning read errors instead of panicking on them.
///
/// # Errors
/// Returns the path and error if a tracked Rust file cannot be inspected or read as UTF-8.
pub fn try_findings(snapshot: &Snapshot, kit_files: &str) -> Result<Vec<String>, String> {
    let mut remaining: BTreeSet<_> = kit_files.lines().collect();
    assert_eq!(remaining.len(), kit_files.lines().count(), "each kit file is listed once");
    let mut findings = Vec::new();
    for path in rust_paths(snapshot) {
        let file = Path::new(path);
        // Like git grep, inspect regular files as stored, not symlink targets.
        if !matches!(snapshot.stored(file).map_err(|error| format!("{path}: {error}"))?, Stored::File(_)) {
            continue;
        }
        let source = snapshot.text(file).map_err(|error| format!("{path}: {error}"))?;
        if let Some(line) = reference_line(source)
            && let Some(finding) = finding(path, line, source, remaining.remove(path))
        {
            findings.push(finding);
        }
    }
    for path in remaining {
        findings.push(format!("{path}: listed kit file has no counter use"));
    }
    Ok(findings)
}
