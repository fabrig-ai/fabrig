//! Keep core children private to their family (jig/docs/design/domain/testing.md, 4).

use super::production;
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

fn workspace_breaches(root: &Path) -> Vec<String> {
    let workspace = read_manifest(&root.join("Cargo.toml"));
    let empty = Table::new();
    let inherited = workspace
        .get("workspace")
        .and_then(|table| table.get("dependencies"))
        .and_then(Value::as_table)
        .unwrap_or(&empty);
    let mut files = Vec::new();
    source_files(root, true, &["Cargo.toml"], &mut files);
    files.sort();
    let mut failures = Vec::new();
    for file in files {
        let path = file.strip_prefix(root).expect("manifest is under the scan root");
        if production(path) {
            let manifest = if path == Path::new("Cargo.toml") { &workspace } else { &read_manifest(&file) };
            failures.extend(breaches(path, manifest, inherited));
        }
    }
    failures
}

pub fn production_manifests_do_not_link_core_children(root: &Path) {
    let failures = workspace_breaches(root);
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

#[test]
fn a_child_dependency_outside_the_kit_is_refused_from_the_workspace_root() {
    use skein_scratch::Scratch;
    use std::fs;

    let scratch = Scratch::new("jig-core-children");
    let root = scratch.path();
    let application = Path::new(&["tem", "per"].concat()).join("crates/outer");
    fs::create_dir_all(root.join(&application)).expect("application directory");
    fs::write(
        root.join("Cargo.toml"),
        "[workspace.dependencies]\nprivate-tasks = { package = 'jig-domain-tasks', path = 'tasks' }\n\
         [package]\nname = 'workspace-root'\n[dependencies]\njig-domain-fleet = { path = 'fleet' }\n",
    )
    .expect("workspace root manifest");
    let manifest = application.join("Cargo.toml");
    fs::write(root.join(&manifest), "[package]\nname = 'outer'\n[dependencies.private-tasks]\nworkspace = true\n")
        .expect("application manifest");
    assert_eq!(
        workspace_breaches(root),
        ["Cargo.toml: jig-domain-fleet".to_owned(), format!("{}: jig-domain-tasks", manifest.display())]
    );
}
