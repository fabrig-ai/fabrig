//! Files compiled by several test binaries of one package (tools/crates/design.md, 3.2).
//! Test binaries are exactly the targets with `test = true`; each tree reads by
//! section 2.1's rules. Exceptions cover a package's files at or below a path,
//! and fail when they cover no shared file. Unreadable sources always fail.
//! One reader serves every target of the run (tools/crates/design.md, 3).

use std::fs;

use fabrig_boundary::shared_test_code::{Exception, Sharing, findings, measure};
use fabrig_boundary::snapshot::Snapshot;
use fabrig_boundary::{Trees, packages};
use serde_json::{Value, json};
use skein_scratch::Scratch;

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let scratch = Scratch::new("boundary-shared-test-code");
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

fn package(scratch: &Scratch, name: &str, directory: &str, targets: &[Value]) -> Value {
    json!({"id": name, "name": name, "manifest_path": scratch.path().join(directory).join("Cargo.toml"), "targets": targets})
}

fn scan(scratch: &Scratch, members: &[Value]) -> (Vec<Sharing>, usize) {
    let metadata = json!({"workspace_members": members.iter().map(|package| &package["id"]).collect::<Vec<_>>(), "packages": members});
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let mut trees = Trees::new(&snapshot);
    let sharings = packages(&metadata.to_string())
        .expect("fixture metadata")
        .iter()
        .map(|package| measure(&snapshot, package, &mut trees))
        .collect();
    (sharings, trees.read())
}

#[test]
fn each_shared_file_names_its_package_and_all_binaries() {
    let scratch = scratch(&[
        ("demo/tests/a.rs", "#[path = \"support/mod.rs\"] mod support;"),
        ("demo/tests/b.rs", "#[path = \"support/mod.rs\"] mod support;"),
        ("demo/tests/c.rs", "#[path = \"support/helper.rs\"] mod helper;"),
        ("demo/tests/support/mod.rs", "mod helper;"),
        ("demo/tests/support/helper.rs", "// helper"),
    ]);
    let (sharings, read) = scan(
        &scratch,
        &[package(
            &scratch,
            "demo",
            "demo",
            &[
                target(&scratch, "test", "a", "demo/tests/a.rs", true),
                target(&scratch, "test", "b", "demo/tests/b.rs", true),
                target(&scratch, "bin", "c", "demo/tests/c.rs", true),
            ],
        )],
    );
    assert_eq!(read, 5);
    assert_eq!(
        findings(&sharings, &[]),
        [
            "demo: demo/tests/support/helper.rs: test a, test b, bin c",
            "demo: demo/tests/support/mod.rs: test a, test b",
        ]
    );
}

#[test]
fn a_files_role_decides_its_children() {
    let scratch = scratch(&[
        ("demo/src/lib.rs", "mod a;"),
        ("demo/src/a.rs", "mod b;"),
        ("demo/src/b.rs", "// root's child"),
        ("demo/src/a/b.rs", "// module's child"),
    ]);
    let (sharings, read) = scan(
        &scratch,
        &[package(
            &scratch,
            "demo",
            "demo",
            &[
                target(&scratch, "lib", "demo", "demo/src/lib.rs", true),
                target(&scratch, "test", "x", "demo/src/a.rs", true),
            ],
        )],
    );
    assert_eq!(read, 4);
    assert_eq!(findings(&sharings, &[]), ["demo: demo/src/a.rs: lib demo, test x"]);
}

#[test]
fn test_flag_alone_selects_test_binaries() {
    let scratch = scratch(&[
        ("demo/src/lib.rs", "#[cfg(test)] #[path = \"../tests/support.rs\"] mod support;"),
        ("demo/tests/a.rs", "mod support;"),
        ("demo/tests/support.rs", "// shared"),
    ]);
    for kind in ["lib", "bin", "test", "bench", "example"] {
        for enabled in [false, true] {
            let (sharings, _) = scan(
                &scratch,
                &[package(
                    &scratch,
                    "demo",
                    "demo",
                    &[
                        target(&scratch, kind, "demo", "demo/src/lib.rs", enabled),
                        target(&scratch, "test", "a", "demo/tests/a.rs", true),
                    ],
                )],
            );
            let expected =
                if enabled { vec![format!("demo: demo/tests/support.rs: {kind} demo, test a")] } else { vec![] };
            assert_eq!(findings(&sharings, &[]), expected, "{kind}, test = {enabled}");
        }
    }
}

#[test]
fn repeated_paths_within_one_binary_are_one_file() {
    let scratch = scratch(&[
        ("tests/a.rs", "mod support; #[path = \"./support.rs\"] mod again; include!(\"support.rs\");"),
        ("tests/support.rs", "// one binary"),
    ]);
    let (sharings, _) =
        scan(&scratch, &[package(&scratch, "demo", "", &[target(&scratch, "test", "a", "tests/a.rs", true)])]);
    assert_eq!(findings(&sharings, &[]), Vec::<String>::new());
}

#[test]
fn files_reached_by_different_packages_are_not_shared_within_either() {
    let scratch = scratch(&[
        ("one/tests/a.rs", "#[path = \"../../two/tests/support.rs\"] mod support;"),
        ("two/tests/b.rs", "mod support;"),
        ("two/tests/support.rs", "// cross-package source"),
    ]);
    let (sharings, _) = scan(
        &scratch,
        &[
            package(&scratch, "one", "one", &[target(&scratch, "test", "a", "one/tests/a.rs", true)]),
            package(&scratch, "two", "two", &[target(&scratch, "test", "b", "two/tests/b.rs", true)]),
        ],
    );
    assert_eq!(findings(&sharings, &[]), Vec::<String>::new());
}

#[test]
fn exceptions_cover_only_the_named_packages_path_and_must_cover_a_finding() {
    let scratch = scratch(&[
        ("tests/a.rs", "mod support; mod support_extra;"),
        ("tests/b.rs", "mod support; mod support_extra;"),
        ("tests/support/mod.rs", "mod helper;"),
        ("tests/support/helper.rs", "// helper"),
        ("tests/support_extra.rs", "// outside directory"),
    ]);
    let (sharings, _) = scan(
        &scratch,
        &[package(
            &scratch,
            "demo",
            "",
            &[target(&scratch, "test", "a", "tests/a.rs", true), target(&scratch, "test", "b", "tests/b.rs", true)],
        )],
    );
    let exceptions = [
        Exception { package: "demo", path: "tests/support", until: "kit" },
        Exception { package: "demo", path: "tests/support_extra.rs", until: "move tests" },
    ];
    assert_eq!(findings(&sharings, &exceptions), Vec::<String>::new());
    assert_eq!(findings(&sharings, &exceptions[..1]), ["demo: tests/support_extra.rs: test a, test b"]);
    let wrong = [Exception { package: "other", path: "tests/support", until: "kit" }];
    assert_eq!(
        findings(&sharings, &wrong),
        [
            "demo: tests/support/helper.rs: test a, test b",
            "demo: tests/support/mod.rs: test a, test b",
            "demo: tests/support_extra.rs: test a, test b",
            "other: tests/support (until kit): remove it: the check's exceptions only shrink",
        ]
    );
    let (single, _) =
        scan(&scratch, &[package(&scratch, "demo", "", &[target(&scratch, "test", "a", "tests/a.rs", true)])]);
    assert_eq!(
        findings(&single, &exceptions),
        [
            "demo: tests/support (until kit): remove it: the check's exceptions only shrink",
            "demo: tests/support_extra.rs (until move tests): remove it: the check's exceptions only shrink",
        ]
    );
}

#[test]
fn source_failures_are_never_excepted_or_skipped() {
    let scratch = scratch(&[("tests/a.rs", "mod missing; include!(env!(\"OTHER\"));")]);
    let (sharings, _) =
        scan(&scratch, &[package(&scratch, "demo", "", &[target(&scratch, "test", "a", "tests/a.rs", true)])]);
    let failures = findings(&sharings, &[Exception { package: "demo", path: "tests", until: "kit" }]);
    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(failures.iter().any(|why| why.starts_with("demo: test a:") && why.contains("missing.rs")), "{failures:?}");
    assert!(
        failures.iter().any(|why| why.starts_with("demo: test a:") && why.ends_with("unsupported include! form")),
        "{failures:?}"
    );
    assert_eq!(failures[2], "demo: tests (until kit): remove it: the check's exceptions only shrink");

    let expected: Vec<_> = failures[..2]
        .iter()
        .cloned()
        .chain(failures[..2].iter().map(|why| why.replacen("test a:", "test b:", 1)))
        .collect();
    let (sharings, read) = scan(
        &scratch,
        &[package(
            &scratch,
            "demo",
            "",
            &[target(&scratch, "test", "a", "tests/a.rs", true), target(&scratch, "test", "b", "tests/a.rs", true)],
        )],
    );
    assert_eq!(read, 2);
    let failures = findings(&sharings, &[Exception { package: "demo", path: "tests", until: "kit" }]);
    assert_eq!(failures, expected);
}
