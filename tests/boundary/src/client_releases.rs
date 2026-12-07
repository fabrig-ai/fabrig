//! Reserve the client release switch for its listed files (temper/docs/design/client/root.md, 1.1).

use std::{collections::BTreeSet, path::Path};

use crate::{
    identifier_line, rust_paths,
    snapshot::{Snapshot, Stored},
};

const SETTER: &str = "release_for_tests";

/// Report references to the setter outside the listed source files.
#[must_use]
pub fn findings(snapshot: &Snapshot, allowed: &str) -> Vec<String> {
    let mut remaining: BTreeSet<_> = allowed.lines().collect();
    assert_eq!(remaining.len(), allowed.lines().count(), "each release switch file is listed once");
    let mut findings = Vec::new();
    for path in rust_paths(snapshot) {
        let file = Path::new(path);
        if !matches!(snapshot.stored(file).unwrap_or_else(|error| panic!("{path}: {error}")), Stored::File(_)) {
            continue;
        }
        let source = snapshot.text(file).unwrap_or_else(|error| panic!("{path}: {error}"));
        if source.contains(SETTER)
            && let Some(line) = identifier_line(source, SETTER)
            && !remaining.remove(path)
        {
            findings.push(format!("{path}:{line}: only listed files may name {SETTER}"));
        }
    }
    for path in remaining {
        findings.push(format!("{path}: listed file does not name {SETTER}"));
    }
    findings
}
