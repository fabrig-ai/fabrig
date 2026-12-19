//! Undeclared files in test suite directories.
//! A suite directory holds the `main.rs` root of a test binary; each `.rs` file
//! at or below it must be reached by some target's module tree of its package.
//! Exceptions must cover a finding; unreadable sources are never excepted.

use std::fs;

use fabrig_boundary::snapshot::Snapshot;
use fabrig_boundary::suite_modules::{Exception, Suites, findings, measure};
use fabrig_boundary::{Trees, packages};
use serde_json::{Value, json};
use skein_scratch::Scratch;

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let scratch = Scratch::new("boundary-suite-modules");
    for (name, source) in files {
        let path = scratch.path().join(name);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("create fixture directory");
        fs::write(path, source).expect("write fixture source");
    }
    scratch
}

fn target(scratch: &Scratch, kind: &str, name: &str, root: &str, test: bool) -> Value {
    json!({"kind": [kind], "name": name, "src_path": scratch.path().join(root), "test": test})
}

fn package(scratch: &Scratch, name: &str, targets: &[Value]) -> Value {
    json!({"id": name, "name": name, "manifest_path": scratch.path().join("Cargo.toml"), "targets": targets})
}

fn scan(scratch: &Scratch, members: &[Value]) -> Vec<Suites> {
    let metadata = json!({"workspace_members": members.iter().map(|package| &package["id"]).collect::<Vec<_>>(), "packages": members});
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let mut trees = Trees::new(&snapshot);
    packages(&metadata.to_string())
        .expect("fixture metadata")
        .iter()
        .map(|package| measure(&snapshot, package, &mut trees))
        .collect()
}

fn demo(scratch: &Scratch, targets: &[Value]) -> Vec<Suites> {
    scan(scratch, &[package(scratch, "demo", targets)])
}

#[test]
fn an_undeclared_file_is_a_finding_naming_its_package_and_path() {
    let scratch = scratch(&[
        ("tests/suite/main.rs", "mod a;"),
        ("tests/suite/a.rs", "// declared"),
        ("tests/suite/b.rs", "// alone"),
    ]);
    let suites = demo(&scratch, &[target(&scratch, "test", "suite", "tests/suite/main.rs", true)]);
    assert_eq!(findings(&suites, &[]), ["demo: tests/suite/b.rs: no module declares it"]);
}

#[test]
fn declared_files_pass() {
    let scratch = scratch(&[
        ("tests/suite/main.rs", "mod a; #[path = \"other/named.rs\"] mod named;"),
        ("tests/suite/a.rs", "mod c;"),
        ("tests/suite/a/c.rs", "// nested"),
        ("tests/suite/other/named.rs", "// by path"),
        ("tests/suite/shared.rs", "// reached by another target"),
        ("tests/second.rs", "#[path = \"suite/shared.rs\"] mod shared;"),
    ]);
    let suites = demo(
        &scratch,
        &[
            target(&scratch, "test", "suite", "tests/suite/main.rs", true),
            target(&scratch, "test", "second", "tests/second.rs", true),
        ],
    );
    assert_eq!(findings(&suites, &[]), Vec::<String>::new());
}

#[test]
fn a_file_reached_only_by_a_non_test_target_is_declared() {
    let scratch = scratch(&[
        ("tests/suite/main.rs", "// nothing"),
        ("tests/suite/helper.rs", "// for the example"),
        ("examples/e.rs", "#[path = \"../tests/suite/helper.rs\"] mod helper;"),
    ]);
    let suites = demo(
        &scratch,
        &[
            target(&scratch, "test", "suite", "tests/suite/main.rs", true),
            target(&scratch, "example", "e", "examples/e.rs", false),
        ],
    );
    assert_eq!(findings(&suites, &[]), Vec::<String>::new());
}

#[test]
fn only_main_rooted_test_binaries_make_suite_directories() {
    let scratch = scratch(&[
        ("tests/x.rs", "// single-file test"),
        ("tests/loose.rs", "// not a suite file"),
        ("src/lib.rs", "// library"),
        ("src/loose.rs", "// not a suite file"),
        ("benches/main.rs", "// not a test binary"),
        ("benches/loose.rs", "// not a suite file"),
    ]);
    let suites = demo(
        &scratch,
        &[
            target(&scratch, "test", "x", "tests/x.rs", true),
            target(&scratch, "lib", "demo", "src/lib.rs", true),
            target(&scratch, "bench", "main", "benches/main.rs", false),
        ],
    );
    assert_eq!(findings(&suites, &[]), Vec::<String>::new());
}

#[test]
fn other_packages_and_non_rust_files_are_not_suite_files() {
    let scratch = scratch(&[
        ("one/tests/suite/main.rs", "#[path = \"../../../two/tests/b.rs\"] mod b;"),
        ("one/tests/suite/data.txt", "not rust"),
        ("two/tests/b.rs", "// elsewhere"),
    ]);
    let suites = scan(
        &scratch,
        &[
            package(&scratch, "one", &[target(&scratch, "test", "suite", "one/tests/suite/main.rs", true)]),
            package(&scratch, "two", &[target(&scratch, "test", "b", "two/tests/b.rs", true)]),
        ],
    );
    assert_eq!(findings(&suites, &[]), Vec::<String>::new());
}

#[test]
fn exceptions_cover_only_the_named_packages_path_and_must_cover_a_finding() {
    let scratch = scratch(&[
        ("tests/suite/main.rs", "// nothing"),
        ("tests/suite/old/a.rs", "// unseen"),
        ("tests/suite/old/b.rs", "// unseen"),
        ("tests/suite/c.rs", "// unseen"),
    ]);
    let suites = demo(&scratch, &[target(&scratch, "test", "suite", "tests/suite/main.rs", true)]);
    let old = Exception { package: "demo", path: "tests/suite/old", until: "restored" };
    let c = Exception { package: "demo", path: "tests/suite/c.rs", until: "removed" };
    assert_eq!(findings(&suites, &[old, c]), Vec::<String>::new());
    let old = Exception { package: "demo", path: "tests/suite/old", until: "restored" };
    assert_eq!(findings(&suites, &[old]), ["demo: tests/suite/c.rs: no module declares it"]);
    let wrong = Exception { package: "other", path: "tests/suite/old", until: "restored" };
    let unused = Exception { package: "demo", path: "tests/suite/gone.rs", until: "never" };
    assert_eq!(
        findings(&suites, &[wrong, unused]),
        [
            "demo: tests/suite/c.rs: no module declares it",
            "demo: tests/suite/old/a.rs: no module declares it",
            "demo: tests/suite/old/b.rs: no module declares it",
            "other: tests/suite/old (until restored): remove it: the check's exceptions only shrink",
            "demo: tests/suite/gone.rs (until never): remove it: the check's exceptions only shrink",
        ]
    );
}

#[test]
fn source_failures_are_never_excepted_or_skipped() {
    let scratch = scratch(&[("tests/suite/main.rs", "mod missing;"), ("tests/suite/extra.rs", "// unseen")]);
    let suites = demo(&scratch, &[target(&scratch, "test", "suite", "tests/suite/main.rs", true)]);
    let exceptions = [Exception { package: "demo", path: "tests", until: "kit" }];
    let failures = findings(&suites, &exceptions);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with("demo: test suite:") && failures[0].contains("missing.rs"), "{failures:?}");
}
