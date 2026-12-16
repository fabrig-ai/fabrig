//! Code finds its paths when it runs (tools/repository-step/design.md, 3).
//! Codec golden bytes stay with every (skein's data/codec/golden.md, 1).

use std::path::Path;

use fabrig_boundary::{
    Package, Target, Trees,
    fixture_paths::{
        build_script_sources, codec_golden_outside_kept_places, compiled_path_findings, compiled_path_lines,
        compiled_path_lines_unfiltered,
    },
    snapshot::Snapshot,
};
use skein_scratch::Scratch;

#[test]
fn codec_golden_paths_keep_only_pins() {
    let paths = [
        "smith/crates/smith-channel/golden/v11/record_frame_full.bin",
        "other/golden/record_row_smallest.bin",
        "other/golden/enum_kind_full.bin",
        "other/golden/enum_kind_smallest.bin",
        "skein/tests/codec/golden/record_every_full.bin",
        "jig/crates/jig-client-view/golden/rendered/record_row_full.txt",
        "other/record_row_full.bin",
        "other/goldenish/record_row_full.bin",
        "skein/tests/codec/goldenish/golden/record_row_full.bin",
    ];
    let offenders: Vec<_> = paths.into_iter().filter(|path| codec_golden_outside_kept_places(path)).collect();
    assert_eq!(offenders, [paths[0], paths[1], paths[2], paths[3], paths[8]]);
}

fn assert_path_lines(source: &str, expected: &[usize]) {
    let lines = compiled_path_lines(source);
    assert_eq!(lines, compiled_path_lines_unfiltered(source), "prefilter: {source:?}");
    assert_eq!(lines, expected, "{source:?}");
}

#[test]
fn cargo_path_macros_are_refused_at_their_source_lines() {
    for (source, lines) in [
        (r#"env!("CARGO_MANIFEST_DIR")"#, &[1][..]),
        (r#"option_env!("CARGO_MANIFEST_PATH")"#, &[1]),
        (r#"std::env!("CARGO_BIN_EXE_temper-box", "missing box")"#, &[1]),
        (r#"::core::env!(r"CARGO_TARGET_TMPDIR")"#, &[1]),
        (r#"env!["CARGO_MANIFEST_DIR",]"#, &[1]),
        (r#"env!{"CARGO_MANIFEST_DIR"}"#, &[1]),
        (r#"env!("CARGO_MANIFEST_\x44IR")"#, &[1]),
        (r#"env!("\x43ARGO_MANIFEST_DIR")"#, &[1]),
        ("\nlet p = env /* note */ ! (\n \"CARGO_MANIFEST_DIR\" );", &[2]),
        ("env\u{200e}!\u{000b}(\"CARGO_MANIFEST_DIR\")", &[1]),
        ("macro_rules! path {\n () => { env!(\"CARGO_MANIFEST_DIR\") };\n}", &[2]),
        (
            "\nlet a = env!(\"CARGO_MANIFEST_DIR\"); let b = option_env!(\"CARGO_MANIFEST_PATH\");\n\n\
             let c = env!(\"CARGO_TARGET_TMPDIR\");",
            &[2, 2, 4],
        ),
    ] {
        assert_path_lines(source, lines);
    }
}

#[test]
fn non_path_macros_and_non_code_are_not_refused() {
    for source in [
        r#"// env!("CARGO_MANIFEST_DIR")"#,
        r#"/// env!("CARGO_MANIFEST_DIR")"#,
        r#"/* /* nested */ env!("CARGO_MANIFEST_DIR") */"#,
        r##"r#"env!("CARGO_MANIFEST_DIR")"#"##,
        r#""env!(\"CARGO_MANIFEST_DIR\")""#,
        r#"std::env::var("CARGO_MANIFEST_DIR")"#,
        r#"std::env::var_os("CARGO_MANIFEST_PATH")"#,
        r#"env!("CARGO_PKG_NAME")"#,
        r#"include!(concat!(env!("OUT_DIR"), "/x.rs"))"#,
        r#"other!("CARGO_MANIFEST_DIR")"#,
    ] {
        assert_path_lines(source, &[]);
    }
}

const COMPILED_PATH: &str = r#"const PATH: &str = env!("CARGO_MANIFEST_DIR");"#;

fn write_source(root: &Path, path: &str, source: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().expect("source directory")).expect("create source directory");
    std::fs::write(file, source).expect("write source");
}

#[test]
fn custom_build_roots_and_their_modules_are_exempt() {
    let scratch = Scratch::new("compiled-path-build-script");
    let root = scratch.path();
    let build = "pkg/build/main.rs";
    write_source(root, build, &format!("mod steps;\n{COMPILED_PATH}"));
    write_source(root, "pkg/build/steps.rs", COMPILED_PATH);
    let snapshot = Snapshot::walked(root).expect("list scratch sources");
    let packages = [Package {
        name: "pkg".to_owned(),
        directory: root.join("pkg"),
        targets: vec![Target {
            name: "build-script-main".to_owned(),
            kinds: vec!["custom-build".to_owned()],
            root: root.join(build),
            test: false,
        }],
    }];
    let sources = build_script_sources(&mut Trees::new(&snapshot), &packages).expect("read build script tree");
    let findings = compiled_path_findings(&snapshot, &sources).expect("scan scratch sources");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn a_compiled_path_in_a_test_kit_is_refused() {
    let scratch = Scratch::new("compiled-path-test-kit");
    let root = scratch.path();
    let kit = "T/testing/K/src/lib.rs";
    write_source(root, kit, &format!("\n{COMPILED_PATH}"));
    let snapshot = Snapshot::walked(root).expect("list scratch sources");
    let sources = build_script_sources(&mut Trees::new(&snapshot), &[]).expect("read build script trees");
    assert_eq!(compiled_path_findings(&snapshot, &sources), Ok(vec![format!("{kit}:2")]));
}
