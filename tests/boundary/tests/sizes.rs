//! Library and generated-family sizes (tools/crates/design.md, 2 and 3.1).
//! Cargo metadata selects workspace libraries. A lexical module-tree scan reads
//! their sources, including cfg(test), path attributes and source includes.
//! Libraries outside generated record code are bounded at 60,000 lines; families
//! sharing a package are bounded at 20,000, by family stem. Lines include
//! blanks and comments. Exceptions only shrink: an unmatched exception fails too.
//! Metadata or a source the check cannot read, and unsupported includes, fail it.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use fabrig_boundary::sizes::{Exception, Package, Size, findings, measure, packages};
use fabrig_boundary::snapshot::Snapshot;
use fabrig_boundary::{Tree, Trees, module_tree};
use serde_json::Value;
use skein_scratch::Scratch;

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let scratch = Scratch::new("boundary-sizes");
    for (name, source) in files {
        let path = scratch.path().join(name);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("create fixture directory");
        fs::write(path, source).expect("write fixture source");
    }
    scratch
}

fn package(scratch: &Scratch) -> Package {
    Package {
        name: "demo".to_owned(),
        directory: scratch.path().to_path_buf(),
        root: scratch.path().join("src/lib.rs"),
    }
}

fn reached(tree: &Tree, scratch: &Scratch) -> BTreeMap<String, usize> {
    tree.files
        .iter()
        .map(|(path, lines)| {
            (path.strip_prefix(scratch.path()).expect("fixture path").to_string_lossy().into_owned(), *lines)
        })
        .collect()
}

fn expected(files: &[(&str, usize)]) -> BTreeMap<String, usize> {
    files.iter().map(|(path, lines)| ((*path).to_owned(), *lines)).collect()
}

#[test]
fn reader_keeps_package_relative_children_and_failures_in_every_tree() {
    let scratch = scratch(&[
        ("shared.rs", "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/part.rs\")); include!(\"missing.rs\");"),
        ("one/part.rs", "// one"),
        ("two/part.rs", "// two"),
    ]);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let mut trees = Trees::new(&snapshot);
    let root = scratch.path().join("shared.rs");
    for package in ["one", "two", "one"] {
        let directory = scratch.path().join(package);
        let tree = trees.tree(&directory, &root);
        let fresh = module_tree(&snapshot, &directory, &root);
        assert_eq!(tree.files, fresh.files);
        assert_eq!(tree.failures, fresh.failures);
        assert_eq!(reached(&tree, &scratch), expected(&[("shared.rs", 1), (&format!("{package}/part.rs"), 1)]));
        assert_eq!(tree.failures.len(), 1);
        assert!(tree.failures[0].starts_with(&format!("{}:", scratch.path().join("missing.rs").display())));
    }
    assert_eq!(trees.read(), 4);
}

#[test]
fn module_files_and_nested_directories() {
    let scratch = scratch(&[
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", "mod c;\n// a\n\n"),
        ("src/b/mod.rs", "// b\n\n\n"),
        ("src/a/c.rs", "// c\n\n\nlast"),
        ("src/unreached.rs", "not part of the library\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(
        reached(&tree, &scratch),
        expected(&[("src/lib.rs", 2), ("src/a.rs", 3), ("src/b/mod.rs", 3), ("src/a/c.rs", 4)])
    );
    assert_eq!(
        findings(&[measure(&snapshot, &package, &mut Trees::new(&snapshot))], 10, 20, &[]),
        ["demo: 12 lines, bound 10"]
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_mod_child_counts_as_a_file() {
    let scratch = scratch(&[("src/lib.rs", "mod alias;\n"), ("src/alias/target.rs", "// real\n")]);
    std::os::unix::fs::symlink("target.rs", scratch.path().join("src/alias/mod.rs")).expect("symlinked module");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let package = package(&scratch);
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(reached(&tree, &scratch), expected(&[("src/lib.rs", 1), ("src/alias/mod.rs", 1)]));
}

#[test]
fn source_prefilter_preserves_children_failures_and_line_counts() {
    for source in ["fn item() {}", "mod child;", "include!(\"child.rs\");", "include!(unsupported!());"] {
        let scratch = scratch(&[("src/lib.rs", source), ("src/child.rs", "// child\n")]);
        let package = package(&scratch);
        let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
        let tree = module_tree(&snapshot, &package.directory, &package.root);
        // Force tokenization with a comment, keeping the tokens and line count the same.
        fs::write(&package.root, format!("{source} // mod include")).expect("fixture source");
        let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
        let unfiltered = module_tree(&snapshot, &package.directory, &package.root);
        assert_eq!(tree.files, unfiltered.files, "{source}");
        assert_eq!(tree.failures, unfiltered.failures, "{source}");
    }
}

#[test]
fn path_attributes_and_test_modules() {
    let scratch = scratch(&[
        ("src/lib.rs", "#[path = \"../extra/x.rs\"] pub mod x;\n#[cfg(test)]\nmod tests;\n"),
        ("extra/x.rs", "#[path = \"sibling.rs\"] mod sibling;\n"),
        ("extra/sibling.rs", "// sibling\n"),
        ("src/tests.rs", "// tests\n\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(
        reached(&tree, &scratch),
        expected(&[("src/lib.rs", 3), ("extra/x.rs", 1), ("extra/sibling.rs", 1), ("src/tests.rs", 2)])
    );
    assert_eq!(measure(&snapshot, &package, &mut Trees::new(&snapshot)).library, 7);
}

#[test]
fn inline_modules_follow_reference_path_rules() {
    let scratch = scratch(&[
        (
            "src/lib.rs",
            "mod inner { mod deep; #[path = \"other.rs\"] mod other; }\nmod a;\nmod b;\n#[path = \"thread_files\"] mod thread { #[path = \"tls.rs\"] mod local; }\n",
        ),
        ("src/inner/deep.rs", "// deep\n"),
        ("src/inner/other.rs", "// other\n"),
        ("src/a.rs", "mod inline { #[path = \"other.rs\"] mod other; }\n"),
        ("src/a/inline/other.rs", "// non-mod-rs\n"),
        ("src/b/mod.rs", "mod inline { #[path = \"other.rs\"] mod other; }\n"),
        ("src/b/inline/other.rs", "// mod-rs\n"),
        ("src/thread_files/tls.rs", "// explicit inline directory\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(
        reached(&tree, &scratch),
        expected(&[
            ("src/lib.rs", 4),
            ("src/inner/deep.rs", 1),
            ("src/inner/other.rs", 1),
            ("src/a.rs", 1),
            ("src/a/inline/other.rs", 1),
            ("src/b/mod.rs", 1),
            ("src/b/inline/other.rs", 1),
            ("src/thread_files/tls.rs", 1)
        ])
    );
    assert_eq!(measure(&snapshot, &package, &mut Trees::new(&snapshot)).library, 11);
}

#[test]
fn includes_follow_sources_skip_build_output_and_report_other_forms() {
    let scratch = scratch(&[
        (
            "src/lib.rs",
            "include!(\"../extra/direct.rs\");\ninclude!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/extra/package.rs\"));\ninclude!(concat!(env!(\"OUT_DIR\"), \"/unread.rs\"));\ninclude!(env!(\"OTHER\"));\ninclude!(concat!(\"not\", \"supported\"));\ninclude!{\"other-form.rs\"}\ninclude_str!(\"missing.txt\"); include_bytes!(\"missing.bin\");\n",
        ),
        ("extra/direct.rs", "include!(r#\"nested.rs\"#);\n"),
        ("extra/package.rs", "// package\n"),
        ("extra/nested.rs", "// nested\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert_eq!(tree.failures, vec![format!("{}: unsupported include! form", package.root.display()); 3]);
    assert_eq!(
        reached(&tree, &scratch),
        expected(&[("src/lib.rs", 7), ("extra/direct.rs", 1), ("extra/package.rs", 1), ("extra/nested.rs", 1)])
    );
    assert_eq!(measure(&snapshot, &package, &mut Trees::new(&snapshot)).library, 10);
}

#[test]
fn comments_and_literals_name_no_modules() {
    let source = r##"// mod ghost;
/// mod ghost;
//! mod ghost;
/* mod ghost; /* nested */ mod ghost; */
/** mod ghost; */
const S: &str = "\" mod ghost;";
const R: &str = r#"mod ghost; \""#;
const B: &[u8] = b"mod ghost;";
const BR: &[u8] = br#"mod ghost;"#;
const C: &CStr = c"mod ghost;";
const CR: &CStr = cr#"mod ghost;"#;
const CH: char = '\'';
const UNICODE: char = '🦀';
fn lifetime<'a>(x: &'a str) { let c = b'\x7b'; }
mod real;
"##;
    let scratch = scratch(&[("src/lib.rs", source), ("src/real.rs", "// real\n")]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(reached(&tree, &scratch), expected(&[("src/lib.rs", 15), ("src/real.rs", 1)]));
    assert_eq!(measure(&snapshot, &package, &mut Trees::new(&snapshot)).library, 16);
}

#[test]
fn missing_sources_fail_and_repeated_paths_count_once() {
    let scratch = scratch(&[
        (
            "src/lib.rs",
            "mod a;\n#[path = \"./a.rs\"] mod again;\ninclude!(\"../src/a.rs\");\nmod missing;\nmod also_missing;\n",
        ),
        ("src/a.rs", "include!(\"lib.rs\");\n// cycle\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert_eq!(tree.failures.len(), 2, "{:?}", tree.failures);
    for name in ["missing.rs", "also_missing.rs"] {
        assert!(tree.failures.iter().any(|why| why.contains(name)), "{:?}", tree.failures);
    }
    assert_eq!(reached(&tree, &scratch), expected(&[("src/lib.rs", 5), ("src/a.rs", 2)]));
    assert_eq!(measure(&snapshot, &package, &mut Trees::new(&snapshot)).library, 7);
    assert_eq!(findings(&[measure(&snapshot, &package, &mut Trees::new(&snapshot))], 10, 20, &[]).len(), 2);
}

#[test]
fn pattern_counts_tests_but_not_generated_records() {
    let record = "// Generated by skein-codegen from people 1. Do not edit.\n".repeat(30);
    let scratch = scratch(&[
        ("src/lib.rs", "mod a;\n#[cfg(test)] mod tests;\n\n#[path = \"generated/people.rs\"] mod people;\n\n"),
        ("src/a.rs", "// a\n\n\n"),
        ("src/tests.rs", "// tests\n\n\n\n"),
        ("src/generated/people.rs", &record),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(
        reached(&tree, &scratch),
        expected(&[("src/lib.rs", 5), ("src/a.rs", 3), ("src/tests.rs", 4), ("src/generated/people.rs", 30)])
    );
    let size = measure(&snapshot, &package, &mut Trees::new(&snapshot));
    assert_eq!(size.library, 12);
    assert_eq!(size.families, BTreeMap::from([("people".to_owned(), 30)]));
}

#[test]
fn family_stems_and_headers_distinguish_records_from_glue() {
    let scratch = scratch(&[
        ("src/lib.rs", "#[path = \"generated/layouts.rs\"] mod layouts;\n"),
        ("src/generated/people.rs", "// Generated by skein-codegen from people 1. Do not edit.\n\n\n\n\n"),
        ("src/generated/tasks.rs", "// Generated by skein-codegen from tasks 3. Do not edit.\n"),
        ("src/generated/store.rs", "// Generated by skein-codegen from store 4. Do not edit.\n\n\n\n"),
        ("src/generated/layouts.rs", "// glue\n\n"),
        ("src/generated/other.rs", "not a record\n"),
        ("src/generated/people.txt", "// Generated by skein-codegen from people 1. Do not edit.\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert!(tree.failures.is_empty(), "{:?}", tree.failures);
    assert_eq!(reached(&tree, &scratch), expected(&[("src/lib.rs", 1), ("src/generated/layouts.rs", 2)]));
    let size = measure(&snapshot, &package, &mut Trees::new(&snapshot));
    assert_eq!(size.library, 3);
    assert_eq!(
        size.families,
        BTreeMap::from([("people".to_owned(), 5), ("tasks".to_owned(), 1), ("store".to_owned(), 4)])
    );
    assert_eq!(findings(&[size], 3, 4, &[]), ["demo people: 5 lines, bound 4"]);
}

#[test]
fn a_single_family_has_no_family_bound() {
    let scratch = scratch(&[
        ("src/lib.rs", "// root\n"),
        ("src/generated/people.rs", "// Generated by skein-codegen from people 1. Do not edit.\n\n\n\n\n"),
    ]);
    let package = package(&scratch);
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture");
    let tree = module_tree(&snapshot, &package.directory, &package.root);
    assert_eq!(tree.failures, Vec::<String>::new());
    assert_eq!(reached(&tree, &scratch), expected(&[("src/lib.rs", 1)]));
    let size = measure(&snapshot, &package, &mut Trees::new(&snapshot));
    assert_eq!(size.library, 1);
    assert_eq!(size.families.values().copied().collect::<Vec<_>>(), [5]);
    assert_eq!(findings(&[size], 1, 1, &[]), Vec::<String>::new());
}

#[test]
fn bounds_and_exceptions_only_shrink_and_report_every_finding() {
    let mut size = Size {
        name: "demo".to_owned(),
        library: 10,
        families: BTreeMap::from([("people".to_owned(), 4), ("tasks".to_owned(), 4)]),
        failures: vec![],
    };
    assert_eq!(findings(&[size], 10, 4, &[]), Vec::<String>::new());
    size = Size {
        name: "demo".to_owned(),
        library: 12,
        families: BTreeMap::from([("people".to_owned(), 6), ("tasks".to_owned(), 5)]),
        failures: vec![],
    };
    assert_eq!(
        findings(
            &[size],
            10,
            4,
            &[Exception { what: "gone", until: "split" }, Exception { what: "demo vanished", until: "G2" }]
        ),
        [
            "demo: 12 lines, bound 10",
            "demo people: 6 lines, bound 4",
            "demo tasks: 5 lines, bound 4",
            "gone (until split): remove it: the check's exceptions only shrink",
            "demo vanished (until G2): remove it: the check's exceptions only shrink"
        ]
    );
    let size = Size {
        name: "demo".to_owned(),
        library: 12,
        families: BTreeMap::from([("people".to_owned(), 6), ("tasks".to_owned(), 4)]),
        failures: vec![],
    };
    assert_eq!(
        findings(
            &[size],
            10,
            4,
            &[Exception { what: "demo", until: "split" }, Exception { what: "demo people", until: "G2" }]
        ),
        Vec::<String>::new()
    );
    let size = Size {
        name: "demo".to_owned(),
        library: 10,
        families: BTreeMap::from([("people".to_owned(), 4), ("tasks".to_owned(), 4)]),
        failures: vec![],
    };
    assert_eq!(
        findings(
            &[size],
            10,
            4,
            &[Exception { what: "demo", until: "split" }, Exception { what: "demo people", until: "G2" }]
        ),
        [
            "demo (until split): remove it: the check's exceptions only shrink",
            "demo people (until G2): remove it: the check's exceptions only shrink"
        ]
    );
}

#[test]
fn metadata_selects_only_workspace_library_kinds_and_requires_readable_fields() {
    let targets: Vec<_> = ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro", "bin", "test"]
        .into_iter()
        .map(|kind| serde_json::json!({"name": kind, "kind": [kind], "src_path": "/workspace/demo/src/../src/root.rs", "test": true}))
        .collect();
    let mut metadata = serde_json::json!({"workspace_members": ["demo"], "packages": [{"id": "demo", "name": "demo", "manifest_path": "/workspace/demo/Cargo.toml", "targets": targets}, {"id": "external"}]});
    let libraries = packages(&metadata.to_string()).expect("fixture metadata");
    assert_eq!(libraries.len(), 6);
    assert!(libraries.iter().all(|package| package.name == "demo"
        && package.directory == Path::new("/workspace/demo")
        && package.root == Path::new("/workspace/demo/src/root.rs")));
    metadata["packages"][0]["targets"][0]["src_path"] = Value::Null;
    assert!(packages(&metadata.to_string()).expect_err("missing source").contains("src_path"));
    assert!(packages("not JSON").is_err());
    assert!(packages("{}").is_err());
}

#[test]
fn metadata_reader_keeps_every_member_and_target_and_requires_their_fields() {
    let mut metadata = serde_json::json!({
        "workspace_members": ["demo", "empty"],
        "packages": [
            {"id": "demo", "name": "demo", "manifest_path": "/workspace/demo/Cargo.toml", "targets": [
                {"name": "a", "kind": ["example"], "src_path": "/workspace/demo/examples/../examples/a.rs", "test": false},
                {"name": "demo", "kind": ["rlib", "staticlib"], "src_path": "/workspace/demo/src/lib.rs", "test": true}
            ]},
            {"id": "empty", "name": "empty", "manifest_path": "/workspace/empty/Cargo.toml", "targets": []},
            {"id": "external"}
        ]
    });
    let members = fabrig_boundary::packages(&metadata.to_string()).expect("fixture metadata");
    assert_eq!(members.len(), 2);
    assert_eq!(members[0].name, "demo");
    assert_eq!(members[0].directory, Path::new("/workspace/demo"));
    assert_eq!(members[1].name, "empty");
    assert!(members[1].targets.is_empty());
    let targets = &members[0].targets;
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].name, "a");
    assert_eq!(targets[0].kinds, ["example"]);
    assert_eq!(targets[0].root, Path::new("/workspace/demo/examples/a.rs"));
    assert!(!targets[0].test);
    assert_eq!(targets[1].kinds, ["rlib", "staticlib"]);
    assert!(targets[1].test);
    for field in ["name", "kind", "src_path", "test"] {
        let mut broken = metadata.clone();
        broken["packages"][0]["targets"][0][field] = Value::Null;
        let why = fabrig_boundary::packages(&broken.to_string()).expect_err("missing target field");
        assert!(why.starts_with("demo:") && why.contains(field), "{why}");
    }
    for field in ["manifest_path", "targets"] {
        let mut broken = metadata.clone();
        broken["packages"][0][field] = Value::Null;
        let why = fabrig_boundary::packages(&broken.to_string()).expect_err("missing package field");
        assert!(why.starts_with("demo:") && why.contains(field), "{why}");
    }
    metadata["workspace_members"] = serde_json::json!(["absent"]);
    assert_eq!(
        fabrig_boundary::packages(&metadata.to_string()).expect_err("missing member"),
        "metadata: workspace member missing from packages"
    );
}
