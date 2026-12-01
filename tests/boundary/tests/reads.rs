//! Scratch workspaces for the outside-reads guard (tools/repository-step/design.md, 4).

use std::{fs, path::Path};

use fabrig_boundary::{Package, reads::findings as check, snapshot::Snapshot};
use skein_scratch::Scratch;

const FIRST_READ: &str = r#"const X: &str = include_str!("../../b/x.txt");"#;
const TWO_READS: &str = concat!(
    "const X: &str = include_str!(\"../../b/x.txt\");\n",
    "const Y: &[u8] = include_bytes!(\"../../b/y.bin\");",
);

fn write(root: &Path, path: &str, source: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("fixture directory")).expect("make fixture directory");
    fs::write(file, source).expect("write fixture file");
}

fn findings(rust: &[(&str, &str)], package_fields: &str, tables: &str, recorded: &str) -> Vec<String> {
    let scratch = Scratch::new("reads-outside");
    let root = scratch.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = ['a', 'b', 'a/boundary']\nresolver = '3'\n\
         [workspace.package]\nreadme = 'README.md'\nlicense-file = 'LICENSE'\n",
    );
    let members = [("a", "a"), ("b", "b"), ("fabrig-boundary", "a/boundary")].map(|(name, dir)| {
        let (fields, tables) = if name == "a" { (package_fields, tables) } else { ("", "") };
        write(
            root,
            &format!("{dir}/Cargo.toml"),
            &format!("[package]\nname = '{name}'\nversion = '0.0.0'\n{fields}{tables}"),
        );
        write(root, &format!("{dir}/src/lib.rs"), "");
        Package { name: name.into(), directory: root.join(dir), targets: Vec::new() }
    });
    for &(path, source) in rust {
        write(root, path, source);
    }
    let snapshot = Snapshot::walked(root).expect("list scratch workspace");
    check(&snapshot, &members, recorded).expect("scan scratch workspace")
}

fn verdict(source: &str, recorded: &str) -> Vec<String> {
    findings(&[("a/src/lib.rs", source)], "", "", recorded)
}

#[test]
fn rust_sites_name_their_lines_and_normalized_paths() {
    let source = r##"const X: &str = include_str!("../../b/x.txt");
const Y: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"), r#"/../b/"#, "./y\x2ebin",
));
include!{ "../../b/z.rs", }
fn paths() {
    let _ = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../b/fixtures");
    let _ = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("b");
    let _ = concat!(env!("CARGO_MANIFEST_DIR"), "/../b");
    let _ = vec![include_str!(r#"../../b/x.txt"#)];
    let _ = PathBuf::from(env!("CARGO_MANIFEST_\x44IR")).as_path().parent().expect("parent").to_path_buf().join("b/document").join(suffix);
    let _ = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("base")).join("../b").canonicalize();
}"##;
    assert_eq!(
        verdict(source, ""),
        [
            "reads outside: a: 9, recorded 0 (tests/boundary/reads-outside.txt)",
            "a/src/lib.rs:1: b/x.txt",
            "a/src/lib.rs:2: b/y.bin",
            "a/src/lib.rs:5: b/z.rs",
            "a/src/lib.rs:7: ../b/fixtures",
            "a/src/lib.rs:8: b",
            "a/src/lib.rs:9: b",
            "a/src/lib.rs:10: b/x.txt",
            "a/src/lib.rs:11: b/document",
            "a/src/lib.rs:12: b",
        ]
    );
}

#[test]
fn manifest_sites_report_each_explicit_or_inherited_path() {
    let package = "build = '../tools/build.rs'\nreadme.workspace = true\nlicense-file = { workspace = true }\n";
    let targets = r#"[lib]
path = '../b/lib.rs'
[[bin]]
name = 'a'
path = "../b/main\u002Ers"
[[test]]
name = 'test'
path = '../b/test.rs'
[[bench]]
name = 'bench'
path = '../b/bench.rs'
[[example]]
name = 'example'
path = '../b/example.rs'
"#;
    assert_eq!(
        findings(&[], package, targets, ""),
        [
            "reads outside: a: 8, recorded 0 (tests/boundary/reads-outside.txt)",
            "a/Cargo.toml:4: tools/build.rs",
            "a/Cargo.toml:5: README.md",
            "a/Cargo.toml:6: LICENSE",
            "a/Cargo.toml:8: b/lib.rs",
            "a/Cargo.toml:11: b/main.rs",
            "a/Cargo.toml:14: b/test.rs",
            "a/Cargo.toml:17: b/bench.rs",
            "a/Cargo.toml:20: b/example.rs",
        ]
    );
}

#[test]
fn inside_paths_and_non_sites_count_nothing() {
    let source = r##"const INPUT: &str = include_str!("../fixtures/a.txt");
include!(concat!(env!("OUT_DIR"), "/gen.rs"));
// include_bytes!("../../b/y.bin");
/* /* nested */ include!("../../b/z.rs"); */
const GENERATED: &str = r#"include_str!("../../b/x.txt")"#;
const TEXT: &str = "include_str!(\"../../b/x.txt\")";
fn runtime() { let _ = Path::new(env!("CARGO_MANIFEST_DIR")).join(suffix).join("../b"); }
"##;
    let targets = "[dependencies]\nb = { path = '../b' }\n";
    assert_eq!(
        findings(&[("a/src/lib.rs", source)], "readme = 'README.md'\nbuild = false\n", targets, ""),
        Vec::<String>::new()
    );
}

#[test]
fn loose_files_count_and_the_deepest_exempt_member_does_not() {
    let rust = [
        ("loose.rs", r#"const X: &str = include_str!("b/x.txt");"#),
        ("a/boundary/src/lib.rs", r#"const X: &str = include_str!("../../../b/x.txt");"#),
    ];
    assert_eq!(
        findings(&rust, "", "", ""),
        ["reads outside: loose.rs: 1, recorded 0 (tests/boundary/reads-outside.txt)", "loose.rs:1: b/x.txt",]
    );
}

#[test]
fn reads_scan_rejects_non_utf8_with_or_without_gate_bytes() {
    for bytes in [b"\xff".as_slice(), b"include_str\xff"] {
        let scratch = Scratch::new("reads-outside-utf8");
        let root = scratch.path();
        write(root, "Cargo.toml", "[workspace]\nmembers = []\n");
        let file = root.join("loose.rs");
        fs::write(&file, bytes).expect("write non-UTF-8 Rust fixture");
        let snapshot = Snapshot::walked(root).expect("list scratch workspace");
        assert_eq!(check(&snapshot, &[], ""), Err(format!("{}: stream did not contain valid UTF-8", file.display())));
    }
}

#[test]
fn recorded_counts_pass_when_equal_to_the_reads() {
    assert_eq!(verdict(FIRST_READ, "# Baseline\na 1\n"), Vec::<String>::new());
}

#[test]
fn above_the_recorded_count_names_every_read() {
    assert_eq!(
        verdict(TWO_READS, "a 1\n"),
        [
            "reads outside: a: 2, recorded 1 (tests/boundary/reads-outside.txt)",
            "a/src/lib.rs:1: b/x.txt",
            "a/src/lib.rs:2: b/y.bin",
        ]
    );
}

#[test]
fn fewer_reads_require_lowering_or_removing_the_line() {
    for (source, recorded, expected) in [
        (FIRST_READ, "a 2\n", "reads outside: a fell to 1 from 2: write \"a 1\" in tests/boundary/reads-outside.txt"),
        ("", "a 1\n", "reads outside: a fell to 0 from 1: remove its line (tests/boundary/reads-outside.txt:1)"),
    ] {
        assert_eq!(verdict(source, recorded), [expected]);
    }
}

#[test]
fn bad_counts_lines_are_refused_at_their_location() {
    let rust = [("a/src/lib.rs", FIRST_READ), ("loose.rs", r#"include_str!("b/x.txt");"#)];
    for (recorded, expected) in [
        (
            "a 1\nloose.rs 1\nmissing 1",
            "tests/boundary/reads-outside.txt:3: not a package or tracked file that can be counted: missing 1",
        ),
        ("loose.rs 1\na 1", "tests/boundary/reads-outside.txt:2: keys must be strictly sorted: a 1"),
        ("a 1\na 1\nloose.rs 1", "tests/boundary/reads-outside.txt:2: keys must be strictly sorted: a 1"),
        ("a 1\nb 0\nloose.rs 1", "tests/boundary/reads-outside.txt:2: expected KEY COUNT with a positive count: b 0"),
        ("a 1\nb\t1\nloose.rs 1", "tests/boundary/reads-outside.txt:2: expected KEY COUNT with a positive count: b\t1"),
    ] {
        assert_eq!(findings(&rust, "", "", recorded), [expected]);
    }
}
