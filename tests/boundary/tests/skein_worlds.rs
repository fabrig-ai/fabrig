//! A world's library is its own (skein/docs/design/testing/layout.md, 1): no package
//! depends on a package under skein/tests/, and no #[path] leaves its package.
//! Exclusions name ignored functions of their tree (skein/docs/design/testing/sweeps.md, 5).
//! One tracked-source walk feeds every source rule (tools/crates/design.md, 3).

use std::{fs, path::Path};

use fabrig_boundary::{
    skein_worlds::{Walk, packages, try_walk, walk, walk_unfiltered, world_edges},
    snapshot::Snapshot,
};
use serde_json::Value;
use skein_scratch::Scratch;

fn tree(files: &[(&str, impl AsRef<[u8]>)]) -> (Scratch, Snapshot) {
    let scratch = Scratch::new("skein-worlds");
    for (name, source) in files {
        let file = scratch.path().join(name);
        fs::create_dir_all(file.parent().expect("fixture source directory")).expect("fixture directory");
        fs::write(file, source).expect("fixture source");
    }
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture sources");
    (scratch, snapshot)
}

fn fixture(files: &[(&str, &str)]) -> Walk {
    let (_scratch, snapshot) = tree(files);
    walk(&snapshot)
}

#[test]
fn dependency_paths_hold_for_every_kind_and_tree() {
    for (directory, dependency, kind, expected) in [
        ("skein/crates/step", "skein/tests/renamed", Value::Null, true),
        ("smith/tests/world", "skein/tests/json", Value::from("dev"), true),
        ("jig/testing/kit", "skein/tests/json", Value::from("build"), true),
        ("temper/crates/app", "skein/tests/json", Value::Null, true),
        ("hearth/crates/app", "skein/tests/json", Value::from("dev"), true),
        ("skein/tests/json", "skein/tests/http", Value::from("dev"), true),
        ("skein/tests/json", "skein/tests/json", Value::from("dev"), false),
        ("skein/tests/json", "skein/testing/json-kit", Value::Null, false),
        ("skein/tests/json", "skein/tests-nearby/kit", Value::Null, false),
    ] {
        let metadata = serde_json::json!({
            "workspace_root": "/workspace",
            "packages": [{
                "name": "consumer", "manifest_path": format!("/workspace/{directory}/Cargo.toml"),
                "dependencies": [{
                    "name": "provider", "rename": "alias", "kind": kind, "target": "cfg(unix)",
                    "path": format!("/workspace/{dependency}/../{}/", Path::new(dependency).file_name().expect("directory").to_string_lossy()),
                }, { "name": "registry", "kind": null }],
            }],
        });
        let failures = world_edges(&packages(&metadata.to_string()));
        let expected = if expected { vec![format!("consumer -> provider: {dependency}")] } else { vec![] };
        assert_eq!(failures, expected, "{directory} -> {dependency}, {kind}");
    }
}

#[test]
fn seam_is_private_to_the_machine_world() {
    for (path, source, expected) in [
        ("skein/tests/forge/machine/src/hand.rs", "use skein_forge_connection::seam::GitHub;", false),
        ("temper/crates/x/src/lib.rs", "use skein_forge_connection::seam::GitHub;", true),
        ("skein/crates/skein-forge-connection/src/lib.rs", "use skein_forge_connection::seam::GitHub;", false),
        ("temper/crates/x/src/lib.rs", "use skein_forge_connection::{Component, seam::{GitHub, Access}};", true),
        ("temper/crates/x/src/lib.rs", "type State = skein_forge_connection::seam::GitHub;", true),
        ("temper/crates/x/src/lib.rs", "use skein_forge_connection::Component;", false),
        ("temper/crates/x/src/lib.rs", r#"const TEXT: &str = "skein_forge_connection::seam::GitHub";"#, false),
    ] {
        let failures = fixture(&[(path, source)]).failures;
        let expected =
            if expected { vec![format!("{path}: seam is private to skein-forge-machine-world")] } else { vec![] };
        assert_eq!(failures, expected, "{path}: {source}");
    }
}

#[test]
fn attributes_stay_within_the_nearest_package() {
    for (source, expected) in [
        ("#[path = \"local.rs\"] mod local;", false),
        ("#[path = \"../shared.rs\"] mod shared;", false),
        ("#[path = \"../../other/src/lib.rs\"] mod other;", true),
        ("#[cfg(any())]\n# [ path = r\"../../other/src/lib.rs\" ] mod other;", true),
        ("// #[path = \"../../other.rs\"]\nconst TEXT: &str = \"path = outside\";", false),
    ] {
        let walk = fixture(&[
            ("skein/outer/Cargo.toml", "[package]\npath = \"../../outside\"\n"),
            ("skein/outer/nested/Cargo.toml", "[package]\npath = \"../../outside\"\n"),
            ("skein/outer/nested/src/lib.rs", source),
        ]);
        let expected = if expected {
            vec!["skein/outer/nested/src/lib.rs: #[path = \"../../other/src/lib.rs\"] leaves skein/outer/nested"]
        } else {
            vec![]
        };
        assert_eq!(walk.failures, expected, "{source}");
    }
}

#[test]
fn exclusions_name_ignored_functions_of_their_tree() {
    let path = "temper/tests/x/tests/suite/fuzzy/a.rs";
    for (function, expected) in [
        ("#[test]\n#[ignore = \"landing train\"]\nfn some_scenario() {}", false),
        ("#[ignore]\nasync fn some_scenario() {}", false),
        ("#[test]\nfn some_scenario() {}", true),
        ("fn another_scenario() {}", true),
        ("#[ignore] mod ignored { fn some_scenario() {} }", true),
        ("// #[ignore]\nfn some_scenario() {}", true),
    ] {
        let walk = fixture(&[
            (path, "\nfn sweep() { Exclusion::new(\"some_scenario\", \"landing train\"); }"),
            ("temper/tests/x/tests/suite/b.rs", function),
        ]);
        let expected = if expected {
            vec![format!("{path}:2: exclusion names some_scenario, no #[ignore]d function of temper")]
        } else {
            vec![]
        };
        assert_eq!(walk.failures, expected, "{function}");
    }
}

#[test]
fn harness_packages_need_no_ignored_scenario() {
    for path in ["skein/testing/skein-world/src/sweep.rs", "skein/tests/world/tests/sweep.rs"] {
        let walk = fixture(&[(path, "fn sweep() { Exclusion::new(\"missing\", \"work\"); }")]);
        assert!(walk.failures.is_empty(), "{path}: {:?}", walk.failures);
    }
    let path = "skein/testing/skein-world-nearby/src/sweep.rs";
    assert_eq!(
        fixture(&[(path, "fn sweep() { Exclusion::new(\"missing\", \"work\"); }")]).failures,
        [format!("{path}:1: exclusion names missing, no #[ignore]d function of skein")],
    );
}

#[test]
fn ignored_scenarios_of_another_tree_do_not_count() {
    let walk = fixture(&[
        ("temper/tests/x/tests/suite/fuzzy/a.rs", "fn sweep() { Exclusion::new(\"some_scenario\", \"work\"); }"),
        ("smith/tests/x/tests/suite/b.rs", "#[ignore = \"work\"] fn some_scenario() {}"),
    ]);
    assert_eq!(
        walk.failures,
        ["temper/tests/x/tests/suite/fuzzy/a.rs:1: exclusion names some_scenario, no #[ignore]d function of temper"],
    );
}

#[test]
fn only_literal_exclusion_arguments_outside_comments_and_literals_count() {
    let path = "jig/tests/x/tests/suite/a.rs";
    let walk = fixture(&[(
        path,
        r##"
// Exclusion::new("comment", "work");
/* /* nested */ Exclusion::new("block_comment", "work"); */
const TEXT: &str = r#"Exclusion::new("raw_string", "work")"#;
const QUOTED: &str = "Exclusion::new(\"string\", \"work\")";
fn sweep() {
    Exclusion::new(SCENARIO, "work");
    Exclusion::new("expression".trim(), "work");
    NotExclusion::new("other_type", "work");
}
make_sweep! { Exclusion /* comment */ :: new(r#"missing"#, "work"); }
fn another() { Exclusion::new("mi\u{73}sing_too", "work"); }
"##,
    )]);
    assert_eq!(
        walk.failures,
        [
            format!("{path}:11: exclusion names missing, no #[ignore]d function of jig"),
            format!("{path}:12: exclusion names missing_too, no #[ignore]d function of jig"),
        ]
    );
}

#[test]
fn one_walk_reads_each_source_and_parses_for_all_rules_once() {
    let source = r#"use skein_forge_connection::seam::GitHub;
#[path = "../../other/src/lib.rs"] mod other;
#[ignore = "landing train"] fn some_scenario() {}
fn sweep() { Exclusion::new("some_scenario", "landing train"); Exclusion::new("missing", "work"); }
"#;
    let walk = fixture(&[
        ("skein/outer/nested/Cargo.toml", ""),
        ("skein/outer/nested/src/lib.rs", source),
        ("temper/crates/x/src/lib.rs", source),
        ("skein/outer/nested/src/main.rs", "fn main() {}"),
    ]);
    assert_eq!(walk.read, 3);
    assert_eq!(walk.parsed, 2);
    assert_eq!(
        walk.failures,
        [
            "skein/outer/nested/src/lib.rs: #[path = \"../../other/src/lib.rs\"] leaves skein/outer/nested",
            "skein/outer/nested/src/lib.rs: seam is private to skein-forge-machine-world",
            "skein/outer/nested/src/lib.rs:4: exclusion names missing, no #[ignore]d function of skein",
            "temper/crates/x/src/lib.rs: seam is private to skein-forge-machine-world",
            "temper/crates/x/src/lib.rs:4: exclusion names missing, no #[ignore]d function of temper",
        ]
    );
}

#[test]
fn routing_prefilters_agree_with_the_reference_walk() {
    let (_scratch, snapshot) = tree(&[
        ("temper/a.rs", r#"fn sweep() { Exclusion::new("scen\x61rio", "work"); }"#),
        ("temper/b.rs", "#[ignore] fn r#scenario() {}"),
        ("temper/c.rs", "#[ignore] fn unrelated() {}"),
        ("smith/a.rs", "#[ignore] fn scenario() {}"),
        ("smith/b.rs", "// #[ignore] fn scenario() {}\nuse skein_forge_connection::Other;"),
        ("smith/c.rs", r##"const TEXT: &str = r#"skein_forge_connection::seam"#;"##),
        ("smith/d.rs", r#"const TEXT: &str = "skein_forge_connection::se\x61m";"#),
        ("smith/e.rs", "// skein_forge_connection::seam"),
        ("smith/f.rs", "use skein_forge_connection::{ /* seam */ seam as private };"),
    ]);
    let filtered = walk(&snapshot);
    let unfiltered = walk_unfiltered(&snapshot);
    assert_eq!(filtered.failures, unfiltered.failures);
    assert_eq!(filtered.failures, ["smith/f.rs: seam is private to skein-forge-machine-world"]);
    assert_eq!(filtered.parsed, 4, "only the relevant ignore and three possible seam uses");
    assert!(filtered.parsed < unfiltered.parsed);
}

fn assert_invalid_utf8(snapshot: &Snapshot) {
    let Err(error) = try_walk(snapshot) else {
        panic!("the world scan must refuse invalid UTF-8");
    };
    assert!(error.contains("invalid.rs: stream did not contain valid UTF-8"), "{error}");
}

#[test]
fn invalid_utf8_with_a_world_marker_fails() {
    let (_scratch, snapshot) = tree(&[("skein/invalid.rs", b"skein_forge_connection::seam \xff")]);
    assert_invalid_utf8(&snapshot);
}

#[test]
fn invalid_utf8_without_a_world_marker_fails() {
    let (_scratch, snapshot) = tree(&[("skein/invalid.rs", b"\xff")]);
    assert_invalid_utf8(&snapshot);
}
