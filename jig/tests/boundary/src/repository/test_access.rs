//! Keep the core's exclusive access in kits and worlds (`jig/docs/design/domain/testing.md`, 4).

use super::production;
use crate::{
    manifest::{source_files, workspace::read_manifest},
    names::engine_core_read,
};
use std::{fs, path::Path};
use toml::{Table, Value};

const GATE: &str = "test-access";

fn entries<'a>(table: &'a Table, name: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    table.get(name).and_then(Value::as_table).into_iter().flatten()
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}

fn dependency_breaches<'a>(
    dependencies: impl Iterator<Item = (&'a String, &'a Value)>,
) -> impl Iterator<Item = String> {
    dependencies
        .filter(|(_, value)| value.get("features").is_some_and(|features| strings(features).any(|f| f == GATE)))
        .map(|(name, _)| format!("dependency {name} enables {GATE}"))
}

pub(crate) fn breaches(path: &Path, manifest: &Table) -> Vec<String> {
    // The same test surfaces excluded by count 6 of the domain API draft.
    if !production(path) {
        return Vec::new();
    }
    let mut failures = Vec::new();
    // Dev-dependencies are allowed even in a production package. Workspace
    // dependency declarations are not dev-only; any inheritor could use them.
    let scopes = std::iter::once(manifest)
        .chain(entries(manifest, "target").filter_map(|(_, value)| value.as_table()))
        .chain(manifest.get("workspace").and_then(Value::as_table));
    for scope in scopes {
        for kind in ["dependencies", "build-dependencies"] {
            failures.extend(dependency_breaches(entries(scope, kind)));
        }
    }
    for (name, enabled) in entries(manifest, "features") {
        for feature in strings(enabled) {
            // A root can declare a dormant gate of its own for its test helpers.
            // No other feature, including `default`, may enable either gate.
            if name == GATE && feature == "jig-domain-core/test-access" {
                continue;
            }
            if feature == GATE || feature.ends_with("/test-access") {
                failures.push(format!("feature {name} enables {feature}"));
            }
        }
    }
    failures.into_iter().map(|finding| format!("{}: {finding}", path.display())).collect()
}

pub fn production_manifests_do_not_enable_test_access(root: &Path) {
    let workspace_path = Path::new("Cargo.toml");
    let workspace = read_manifest(&root.join(workspace_path));
    let mut failures = breaches(workspace_path, &workspace);
    for member in strings(&workspace["workspace"]["members"]) {
        let path = Path::new(member).join("Cargo.toml");
        let manifest = read_manifest(&root.join(&path));
        failures.extend(breaches(&path, &manifest));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn production_source_does_not_read_through_engine_core(root: &Path) {
    let mut files = Vec::new();
    source_files(root, true, &[".rs"], &mut files);
    files.sort();
    let mut failures = Vec::new();
    for file in files {
        let path = file.strip_prefix(root).expect("source is under the workspace root");
        if !production(path) || path.starts_with("jig/crates/jig-domain-core") || path.ends_with("tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&file).expect("source is readable");
        if let Some(line) = engine_core_read(&source) {
            failures.push(format!("{}:{line}: read through Engine::core", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
