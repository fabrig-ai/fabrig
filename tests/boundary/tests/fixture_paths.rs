//! Fixture writers find the checkout when they run (skein's testing-strategy.md, 8).
//! The text check includes comments and strings, and ignores whitespace around
//! the manifest macro. Its own matcher examples are excluded, as in outward.rs.
//! Kits find binaries without the caller's Cargo variables (tools/crates/design.md, 3.2).
//! Codec golden bytes stay with every (skein's data/codec/golden.md, 1).

use fabrig_boundary::fixture_paths::{codec_golden_outside_kept_places, compiled_fixture_path};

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

#[test]
fn rewrite_sources_need_runtime_paths() {
    for source in [
        r#"SKEIN_CODEGEN_WRITE env!("CARGO_MANIFEST_DIR")"#,
        r#"SKEIN_CODEGEN_WRITE concat!(env!("CARGO_MANIFEST_DIR"), "/golden")"#,
        "SKEIN_CODEGEN_WRITE env! ( \n \"CARGO_MANIFEST_DIR\" )",
        r#"temper_test_env::rewrite() env!("CARGO_MANIFEST_DIR")"#,
    ] {
        assert!(compiled_fixture_path(source), "{source}");
    }
    for source in
        ["SKEIN_CODEGEN_WRITE skein_scratch::paths::package()", r#"std::fs::read(env!("CARGO_MANIFEST_DIR"))"#]
    {
        assert!(!compiled_fixture_path(source), "{source}");
    }
}
