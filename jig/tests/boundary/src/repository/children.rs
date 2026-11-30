//! Keep core children private to their family (jig/docs/design/domain/testing.md, 4).

use crate::manifest::{
    source_files,
    workspace::{dependency_name, read_manifest},
};
use std::path::Path;
use toml::{Table, Value};

const OWNERS: [&str; 3] = ["jig-domain-contract", "jig-domain-core", "jig-domain-core-vocabulary"];
const CHILDREN: [&str; 8] = [
    "jig-domain-accounts",
    "jig-domain-authority",
    "jig-domain-brief",
    "jig-domain-fleet",
    "jig-domain-notes",
    "jig-domain-people",
    "jig-domain-tasks",
    "jig-domain-views",
];

pub(super) fn core_family(name: &str) -> bool {
    OWNERS.contains(&name) || CHILDREN.contains(&name)
}

fn production(path: &Path) -> bool {
    !path.iter().any(|part| matches!(part.to_str(), Some("tests" | "testing" | "benchmarks")))
}

fn breaches(path: &Path, manifest: &Table, inherited: &Table) -> Vec<String> {
    let name = manifest.get("package").and_then(|package| package.get("name")).and_then(Value::as_str);
    if name.is_none_or(core_family) {
        return Vec::new();
    }
    let targets = manifest.get("target").and_then(Value::as_table).into_iter().flat_map(Table::values);
    std::iter::once(manifest)
        .chain(targets.filter_map(Value::as_table))
        .filter_map(|scope| scope.get("dependencies").and_then(Value::as_table))
        .flatten()
        .map(|(key, value)| dependency_name(key, value, inherited))
        .filter(|name| CHILDREN.contains(name))
        .map(|name| format!("{}: {name}", path.display()))
        .collect()
}

pub fn production_manifests_do_not_link_core_children(root: &Path) {
    let manifest = root.join("Cargo.toml");
    let workspace = read_manifest(&if manifest.is_file() {
        manifest
    } else {
        root.parent().expect("kit is under the workspace").join("Cargo.toml")
    });
    let inherited = workspace["workspace"]["dependencies"].as_table().expect("workspace dependencies");
    let mut files = Vec::new();
    source_files(root, true, &["Cargo.toml"], &mut files);
    files.sort();
    let mut failures = Vec::new();
    for file in files {
        let path = file.strip_prefix(root).expect("manifest is under the scan root");
        if production(path) {
            failures.extend(breaches(path, &read_manifest(&file), inherited));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_production_manifest_may_name_a_child_only_for_development() {
    let inherited =
        "private-tasks = { package = 'jig-domain-tasks', path = 'tasks' }".parse::<Table>().expect("workspace fixture");
    let path = Path::new("crates/outer/Cargo.toml");
    let package = "[package]\nname = 'outer'\n";
    for (edge, expected) in [
        ("[dependencies]\njig-domain-people = { path = 'people' }", Some("jig-domain-people")),
        ("[target.'cfg(unix)'.dependencies.private-tasks]\nworkspace = true", Some("jig-domain-tasks")),
        ("[dev-dependencies.private-tasks]\nworkspace = true", None),
    ] {
        let manifest = format!("{package}{edge}").parse::<Table>().expect("package fixture");
        let failures = breaches(path, &manifest, &inherited);
        let expected: Vec<_> = expected.into_iter().map(|name| format!("{}: {name}", path.display())).collect();
        assert_eq!(failures, expected, "{edge}");
    }
}
