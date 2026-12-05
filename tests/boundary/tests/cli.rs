//! Fixtures for CLI layout, plumbing, manifests and shrinking exceptions.

use std::{fs, os::unix::fs::symlink, path::Path};

use fabrig_boundary::cli::{
    Binary, Exception, binaries, judged, layout_findings, main_findings, manifest_findings, members,
    snapshot_test_access_findings, source_path, test_access_findings,
};
use fabrig_boundary::snapshot::Snapshot;
use skein_scratch::Scratch;

#[test]
fn exceptions_only_shrink() {
    let exception = || Exception { what: "demo first", until: "demo's round" };
    for (findings, exceptions, expected) in [
        (vec![], vec![], None),
        (vec!["demo first"], vec![exception()], None),
        (vec!["demo first", "demo second"], vec![], Some("demo: demo first\ndemo: demo second")),
        (
            vec![],
            vec![exception()],
            Some("demo: demo first (until demo's round): remove it: the check's exceptions only shrink"),
        ),
        (
            vec!["demo second"],
            vec![exception()],
            Some(
                "demo: demo second\ndemo: demo first (until demo's round): remove it: the check's exceptions only shrink",
            ),
        ),
    ] {
        let findings: Vec<_> = findings.into_iter().map(str::to_owned).collect();
        assert_eq!(judged("demo", &findings, &exceptions).as_deref(), expected);
    }
}

#[test]
fn a_fuzz_target_exception_requires_its_finding() {
    let exceptions = [Exception { what: "demo fuzz", until: "never: a fuzz target" }];
    assert_eq!(judged("demo", &["demo fuzz".to_owned()], &exceptions), None);
    assert_eq!(
        judged("demo", &[], &exceptions).as_deref(),
        Some("demo: demo fuzz (until never: a fuzz target): remove it: the check's exceptions only shrink")
    );
}

#[test]
fn layout_requires_the_named_package_path_and_no_library_or_other_binary() {
    for (package, path, extra, expected) in [
        ("demo", "/workspace/skein/bin/demo/main.rs", None, vec![]),
        ("demo", "/workspace/skein/bin/demo/../demo/main.rs", Some("test"), vec![]),
        ("other", "/workspace/skein/bin/demo/main.rs", None, vec!["other demo"]),
        ("demo", "/workspace/skein/bin/demo/src/main.rs", None, vec!["demo demo"]),
        ("demo", "/workspace/other/bin/demo/main.rs", None, vec!["demo demo"]),
        ("demo", "/workspace/skein/bin/demo/main.rs", Some("lib"), vec!["demo demo"]),
        ("demo", "/workspace/skein/bin/demo/main.rs", Some("cdylib"), vec!["demo demo"]),
        ("demo", "/workspace/skein/bin/demo/main.rs", Some("bin"), vec!["demo demo", "demo helper"]),
    ] {
        let mut targets = vec![serde_json::json!({ "name": "demo", "kind": ["bin"], "src_path": path })];
        if let Some(kind) = extra {
            targets.push(serde_json::json!({
                "name": "helper", "kind": [kind], "src_path": "/workspace/skein/bin/helper/main.rs"
            }));
        }
        let metadata = serde_json::json!({
            "workspace_root": "/workspace", "packages": [{ "name": package, "targets": targets }]
        });
        let binaries = binaries(&metadata.to_string()).expect("the fixture's metadata reads");
        assert_eq!(layout_findings(&binaries), expected, "{metadata}");
    }
}

#[test]
fn main_size_counts_all_lines_and_requires_readable_sources() {
    let binaries =
        [Binary { package: "demo".to_owned(), name: "demo".to_owned(), path: "demo/main.rs".to_owned(), alone: true }];
    for (source, expected) in [
        ("// comment\n".repeat(30), vec![]),
        ("\n".repeat(31), vec!["demo demo"]),
        (format!("{}last line", "line\n".repeat(30)), vec!["demo demo"]),
    ] {
        assert_eq!(main_findings(&binaries, |_| Ok(source.as_str())).expect("readable"), expected);
    }
    assert_eq!(
        main_findings(&binaries, |_| Err("unreadable".to_owned())),
        Err("demo demo: demo/main.rs: unreadable".to_owned())
    );
}

#[test]
fn features_are_found_in_every_dependency_form_and_only_external_root_entries_are_exempt() {
    for (root, source, expected) in [
        (false, "[features]\n", vec!["[features]"]),
        (false, "['features'] # a table comment\n", vec!["[features]"]),
        (false, "[dependencies]\ndemo = { path = 'demo', optional = false }\n", vec!["demo"]),
        (false, "[dev-dependencies]\ndemo = { workspace = true, default-features = true }\n", vec!["demo"]),
        (false, "[build-dependencies]\n'demo' = { workspace = true, features = [] }\n", vec!["demo"]),
        (
            false,
            "[target.'cfg(unix)'.dependencies]\ndemo = { workspace = true, features = ['one', 'two'] }\n",
            vec!["demo"],
        ),
        (
            false,
            "[target.'cfg(target_os = \"a.b\")'.dev-dependencies.demo]\nworkspace = true\nfeatures = []\n",
            vec!["demo"],
        ),
        (false, "[target.'cfg(unix)'.build-dependencies]\ndemo.workspace = true\ndemo.features = []\n", vec!["demo"]),
        (false, "[dependencies.demo]\nworkspace = true\noptional = true\nfeatures = []\n", vec!["demo"]),
        (false, "[\"dependencies\"]\ndemo = { workspace = true, features = [] }\n", vec!["demo"]),
        (false, "[dependencies]\ndemo = { workspace = true }\nother.workspace = true\n", vec![]),
        (
            false,
            "[dependencies]\ndemo = { path = 'demo', version = 'features # optional', package = 'features' } # features = []\n",
            vec![],
        ),
        (false, "[package.metadata]\nfeatures = []\noptional = true\n", vec!["features"]),
        (
            true,
            "[workspace.dependencies]\ndemo = { version = '1', features = ['one', 'two'], optional = true }\n",
            vec![],
        ),
        (true, "[workspace.dependencies]\ndemo = { path = 'demo', features = [] }\n", vec!["demo"]),
        (true, "[workspace.dependencies]\ndemo = { path = 'demo', optional = false }\n", vec!["demo"]),
        (true, "[workspace.dependencies]\ndemo = { path = 'demo', default-features = true }\n", vec!["demo"]),
        (true, "[workspace.dependencies.demo]\nfeatures = []\npath = 'demo'\n", vec!["demo"]),
        (true, "[workspace.dependencies]\ndemo.features = []\ndemo.path = 'demo'\n", vec!["demo"]),
        (true, "[workspace.dependencies]\ndemo = { path = 'demo' }\n", vec![]),
    ] {
        let expected: Vec<_> = expected.into_iter().map(|finding| format!("Cargo.toml: {finding}")).collect();
        assert_eq!(manifest_findings("Cargo.toml", source, root).expect("the fixture reads"), expected, "{source}");
    }
}

#[test]
fn no_member_is_exempt_from_the_feature_rule() {
    let core = "jig/crates/jig-domain-core/Cargo.toml";
    let member = "jig/examples/member/Cargo.toml";
    let world = "jig/tests/world/Cargo.toml";
    for (manifest, source, expected) in [
        (core, "[features]\ntest-access = []\n", "[features]"),
        (core, "[features]\ntest-access = []\nother = []\n", "[features]"),
        (member, "[features]\ntest-access = []\n", "[features]"),
        (
            member,
            "[dev-dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
            "jig-domain-core",
        ),
        (
            world,
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
            "jig-domain-core",
        ),
        (
            member,
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
            "jig-domain-core",
        ),
        (
            world,
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access', 'other'] }\n",
            "jig-domain-core",
        ),
        (
            world,
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access'], optional = true }\n",
            "jig-domain-core",
        ),
        (
            member,
            "[dependencies]\njig-domain-core = { workspace = true, default-features = false }\n",
            "jig-domain-core",
        ),
        (member, "[[test]]\nname = 'suite'\nrequired-features = ['test-access']\n", "required-features"),
        (member, "[[bin]]\nname = 'demo'\n'required-features' = []\n", "required-features"),
        (member, "package.metadata.nested = [{ 'default-features' = true }]\n", "default-features"),
        (member, "dependencies = { demo = { workspace = true, features = [] } }\n", "demo"),
    ] {
        assert_eq!(
            manifest_findings(manifest, source, false).expect("the fixture reads"),
            [format!("{manifest}: {expected}")],
            "{source}"
        );
    }
}

#[test]
fn only_test_paths_and_core_declarations_may_name_test_access() {
    let source = "\n// some Rust\nuse jig_domain_core::test_access;\n";
    for path in [
        "jig/crates/jig-domain-core/src/lib.rs",
        "jig/crates/jig-domain-core/src/test_access.rs",
        "jig/testing/kit/src/a.rs",
        "jig/tests/world/src/a.rs",
        "tests/boundary/src/a.rs",
        "temper/crates/demo/src/tests/a.rs",
        "temper/crates/demo/src/route/tests.rs",
        "temper/crates/demo/tests/suite.rs",
    ] {
        assert!(test_access_findings(path, source).is_empty(), "{path}");
    }
    for path in [
        "temper/crates/demo/src/lib.rs",
        "temper/crates/demo/src/test_access.rs",
        "temper/crates/demo/src/testing/a.rs",
        "temper/crates/demo/src/not_tests/a.rs",
        "jig/crates/jig-domain-core/src/routing/lib.rs",
    ] {
        assert_eq!(test_access_findings(path, source), [format!("{path}:3: only test sources may name test_access")]);
    }
}

#[test]
fn the_test_access_rule_reads_whole_words_in_comments_and_strings_too() {
    let path = "temper/crates/demo/src/lib.rs";
    let source = "// test_access_more or more_test_access\n// test_access\nconst NAME: &str = \"test_access\";\n";
    assert_eq!(
        test_access_findings(path, source),
        [
            format!("{path}:2: only test sources may name test_access"),
            format!("{path}:3: only test sources may name test_access")
        ]
    );
}

#[test]
fn snapshot_test_access_prefilter_keeps_the_unfiltered_findings() {
    let scratch = Scratch::new("cli-access-prefilter");
    let root = scratch.path();
    let rust_sources = [
        ("src/lib.rs", "use jig_domain_core::test_access;\n// test_access\nconst NAME: &str = r#\"test_access\"#;\n"),
        ("src/other.rs", "// test_accessor\n"),
        ("jig/tests/world/src/lib.rs", "// test_access\n"),
        ("jig/testing/kit/src/lib.rs", "// test_access\n"),
        ("src/tests.rs", "// test_access\n"),
    ];
    for (path, text) in rust_sources {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("fixture parent")).expect("make fixture directories");
        fs::write(file, text).expect("write Rust fixture");
    }
    fs::write(root.join("notes.md"), "test_access\n").expect("write non-Rust fixture");
    let snapshot = Snapshot::walked(root).expect("list fixture paths");

    let unfiltered: Vec<_> =
        rust_sources.into_iter().flat_map(|(path, text)| test_access_findings(path, text)).collect();
    assert_eq!(
        unfiltered,
        [
            "src/lib.rs:1: only test sources may name test_access",
            "src/lib.rs:2: only test sources may name test_access",
            "src/lib.rs:3: only test sources may name test_access",
        ]
    );
    assert_eq!(snapshot_test_access_findings(&snapshot).expect("scan fixture paths"), unfiltered);
}

#[test]
fn snapshot_test_access_skips_non_utf8_without_the_name() {
    let scratch = Scratch::new("cli-access-noncandidate");
    fs::write(scratch.path().join("unrelated.rs"), b"\xff\n").expect("write non-UTF-8 Rust fixture");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture paths");
    assert_eq!(snapshot_test_access_findings(&snapshot), Ok(Vec::new()));
}

#[test]
fn snapshot_test_access_names_the_non_utf8_candidate() {
    let scratch = Scratch::new("cli-access-bad-utf8");
    let path = "invalid.rs";
    let file = scratch.path().join(path);
    fs::write(&file, b"\xfftest_access\n").expect("write non-UTF-8 Rust fixture");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture paths");
    let why = fs::read_to_string(file).expect_err("non-UTF-8 fixture");
    assert_eq!(snapshot_test_access_findings(&snapshot), Err(format!("{path}: {why}")));
}

#[test]
fn snapshot_test_access_names_the_unreadable_source() {
    let scratch = Scratch::new("cli-access-missing");
    let path = "missing.rs";
    let file = scratch.path().join(path);
    fs::write(&file, "// test_access\n").expect("write Rust fixture");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture paths");
    fs::remove_file(&file).expect("remove listed source");
    let why = fs::read(file).expect_err("removed fixture");
    assert_eq!(snapshot_test_access_findings(&snapshot), Err(format!("{path}: {why}")));
}

#[test]
fn snapshot_test_access_follows_a_symlinked_source() {
    let scratch = Scratch::new("cli-access-symlink");
    let root = scratch.path();
    fs::write(root.join("target.txt"), "// test_access\n").expect("write symlink target");
    symlink("target.txt", root.join("linked.rs")).expect("make symlinked Rust fixture");
    let snapshot = Snapshot::walked(root).expect("list fixture paths");
    assert_eq!(
        snapshot_test_access_findings(&snapshot).expect("scan symlinked source"),
        ["linked.rs:1: only test sources may name test_access"]
    );
}

#[test]
fn members_must_name_a_path_or_inherit_in_every_dependency_form() {
    for (root, source, expected) in [
        (false, "[dependencies]\ndemo = \"1\"\n", vec!["demo is not inherited"]),
        (false, "[dev-dependencies]\ndemo = '1'\n", vec!["demo is not inherited"]),
        (false, "[build-dependencies]\ndemo.version = '1'\n", vec!["demo is not inherited"]),
        (false, "[target.'cfg(unix)'.dev-dependencies]\ndemo = { version = \"1\" }\n", vec!["demo is not inherited"]),
        (false, "[dependencies.demo]\nversion = \"1\"\n", vec!["demo is not inherited"]),
        (false, "[dependencies]\ndemo = { workspace = false }\n", vec!["demo is not inherited"]),
        (false, "[dependencies]\ndemo = { workspace = 'true' }\n", vec!["demo is not inherited"]),
        (false, "[dependencies]\ndemo.workspace = true\n", vec![]),
        (false, "[dependencies]\ndemo = { workspace = true }\n", vec![]),
        (false, "[dependencies.demo]\nworkspace = true\n", vec![]),
        (false, "[dependencies]\ndemo = { path = \"demo\" }\n", vec![]),
        (false, "[dependencies]\ndemo.path = 'demo'\n", vec![]),
        (false, "[dependencies.demo]\npath = 'demo'\n", vec![]),
        (true, "[workspace.dependencies]\ndemo = { version = \"1\" }\n", vec![]),
        (true, "[workspace.dependencies]\ndemo = '1'\n", vec![]),
        (true, "[workspace.dependencies]\ndemo.version = '1'\n", vec![]),
        (true, "[workspace.dependencies.demo]\nversion = '1'\n", vec![]),
        (false, "[dependencies]\ndemo = { version = '1', features = [] }\n", vec!["demo", "demo is not inherited"]),
    ] {
        let expected: Vec<_> = expected.into_iter().map(|finding| format!("member/Cargo.toml: {finding}")).collect();
        assert_eq!(
            manifest_findings("member/Cargo.toml", source, root).expect("the fixture reads"),
            expected,
            "{source}"
        );
    }
}

#[test]
fn unreadable_dependency_lines_members_and_metadata_fail() {
    for source in [
        "[dependencies]\nnot a dependency\n",
        "[dependencies]\ndemo = false\n",
        "[dependencies]\ndemo = { features = [\n'one',\n] }\n",
        "[dependencies]\ndemo = { optional = }\n",
        "[dependencies]\ndemo = { features = ['one' }\n",
        "[dependencies]\ndemo = { features = ['one] }\n",
        "[dependencies]\n'demo.other' = { optional = true }\n",
        "[dependencies.demo.extra]\nfeatures = []\n",
        "[other.dependencies]\ndemo = { optional = true }\n",
    ] {
        let failure = manifest_findings("demo/Cargo.toml", source, false).expect_err("an unread line fails");
        assert!(failure.starts_with("demo/Cargo.toml:"), "{failure}");
        assert!(failure.contains("does not read"), "{failure}");
    }
    assert_eq!(
        members("[workspace] # comment\ndefault-members = ['other']\nmembers = [\n'demo', # comment\n'other',\n]\n")
            .expect("members read"),
        ["demo", "other"]
    );
    for source in ["", "[workspace]\n", "[workspace]\nmembers = ['demo', unread]\n"] {
        assert!(members(source).is_err(), "{source}");
    }
    for metadata in [
        "not JSON".to_owned(),
        serde_json::json!({ "workspace_root": "relative", "packages": [] }).to_string(),
        serde_json::json!({ "workspace_root": "/workspace", "packages": [{ "name": "demo" }] }).to_string(),
        serde_json::json!({
            "workspace_root": "/workspace", "packages": [{ "name": "demo", "targets": [
                { "name": "demo", "kind": [null], "src_path": "/workspace/skein/bin/demo/main.rs" }
            ] }]
        })
        .to_string(),
    ] {
        assert!(binaries(&metadata).is_err(), "{metadata}");
    }
    for source in ["/outside/main.rs", "/workspace/../main.rs", "/workspace"] {
        assert!(source_path(Path::new("/workspace"), source).is_err(), "{source}");
    }
}
