//! Scratch-tree tests for the authored benchmark guard rule (tools/repository-step/design.md, 3).

use fabrig_boundary::smith::authored_guard_breaches;
use fabrig_boundary::snapshot::Snapshot;
use skein_scratch::Scratch;
use std::fs;

const TASK: &str = "smith/benchmarks/tasks/probes/tools/task.toml";
const OTHER_TASK: &str = "smith/benchmarks/tasks/fixtures/tools/task.toml";
const DOMAIN: (&str, &str) =
    ("smith/crates/smith-domain-tools/Cargo.toml", "[package]\nname = \"smith-domain-tools\"\n");

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let tree = Scratch::new("boundary-smith");
    for (name, text) in files {
        let path = tree.path().join(name);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("create fixture directory");
        fs::write(path, text).expect("write fixture file");
    }
    tree
}

fn breaches(tree: &Scratch) -> Vec<String> {
    authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture"))
}

#[test]
fn a_guard_can_name_each_kind_of_smith_package() {
    let tree = scratch(&[
        (TASK, r#"guards = ["smith", "smith-bench", "smith-domain-tools", "smith-shapes", "smith-run-world"]"#),
        ("smith/Cargo.toml", "[package]\nname = \"smith\"\n"),
        ("smith/benchmarks/Cargo.toml", "[package]\nname = \"smith-bench\"\n"),
        DOMAIN,
        ("smith/testing/smith-shapes/Cargo.toml", "[package]\nname = \"smith-shapes\"\n"),
        ("smith/tests/run/Cargo.toml", "[package]\nname = \"smith-run-world\"\n"),
    ]);
    assert_eq!(breaches(&tree), Vec::<String>::new());
}

#[test]
fn every_guard_naming_no_smith_package_is_reported() {
    let tree = scratch(&[
        (TASK, r#"guards = ["smith-domain-tools", "smith-domain-run", "domain/tools.md, section 5.3"]"#),
        (OTHER_TASK, r#"guards = ["seed", "nested", "run"]"#),
        DOMAIN,
        ("smith/benchmarks/tasks/fixtures/tools/seed/Cargo.toml", "[package]\nname = \"seed\"\n"),
        ("smith/crates/smith-domain-tools/nested/Cargo.toml", "[package]\nname = \"nested\"\n"),
        ("smith/tests/run/Cargo.toml", "[package]\nname = \"smith-run-world\"\n"),
    ]);
    assert_eq!(
        breaches(&tree),
        [
            format!("{OTHER_TASK}: guards[0]: \"seed\": names no smith package"),
            format!("{OTHER_TASK}: guards[1]: \"nested\": names no smith package"),
            format!("{OTHER_TASK}: guards[2]: \"run\": names no smith package"),
            format!("{TASK}: guards[1]: \"smith-domain-run\": names no smith package"),
            format!("{TASK}: guards[2]: \"domain/tools.md, section 5.3\": names no smith package"),
        ]
    );
}

#[test]
fn a_guard_that_is_no_string_is_refused() {
    let tree = scratch(&[(TASK, "guards = [3]"), DOMAIN]);
    assert_eq!(breaches(&tree), [format!("{TASK}: guards[0]: 3: expected a string")]);
}

#[test]
fn an_unparsable_smith_manifest_is_reported() {
    let tree =
        scratch(&[(TASK, r#"guards = ["smith-domain-tools"]"#), DOMAIN, ("smith/tests/run/Cargo.toml", "[package")]);
    let found = breaches(&tree);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("smith/tests/run/Cargo.toml: cannot parse manifest: "), "{found:?}");
}

#[test]
fn a_manifest_without_guards_passes() {
    let tree = scratch(&[(TASK, "id = \"tools\"\n")]);
    assert_eq!(breaches(&tree), Vec::<String>::new());
}
