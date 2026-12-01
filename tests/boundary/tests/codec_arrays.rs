//! Generated codecs name widths, not schema counts (temper's draft/archive/codec-shape.md, 6.1).

use std::{fs, process::Command};

use fabrig_boundary::{
    codec_arrays::{counted_arrays, findings, parsed_counted_arrays, try_findings},
    snapshot::Snapshot,
};

#[test]
fn only_fixed_byte_array_types_are_permitted() {
    for (source, count) in [
        ("struct Fixed { width: [u8; 32], bytes: Box<[u8]> }", 0),
        ("const NAMES: &[&str] = &[\"one\"]; fn values() -> Box<[u32]> { todo!() }", 0),
        ("struct Parts { flags: [bool; 4] }", 1),
        ("fn values() -> [u32; 8] { [0; 8] }", 1),
        ("struct Nested { widths: Box<[[u8; 4]; 2]> }", 1),
        ("// [bool; 4]\nconst TEXT: &str = \"[u32; 8]\";", 0),
    ] {
        assert_eq!(counted_arrays(source), count, "{source}");
    }
}

#[test]
fn the_prefilter_keeps_every_counted_array_candidate() {
    for (source, expected) in [
        ("struct Fixed { bytes: [u8 /* width */; 32] }", false),
        ("struct Nested { bytes: [[u8; 4]; 2] }", true),
        ("struct Count { flags: [ /* ] */ bool; 4] }", true),
        ("struct Count { flags: [u8x; 4] }", true),
        ("struct Count { flags: [(u8); 4] }", true),
        ("// [bool; 4]", false),
        (r##"const TEXT: &str = r#"[u32; 8]"#;"##, false),
        (r#"const TEXT: &str = "[bo\x6fl; 4]";"#, false),
        (r#"const TEXT: &str = "\x5bu32\x3b 8]";"#, false),
        ("fn slice() -> [u32] { todo!() }", false),
        ("const BYTES: &[u8] = &[0; 4];", true),
        ("#[expect(clippy::too_many_lines, reason = \"[bool; 4]\")] fn fine() {}", false),
    ] {
        let parsed = syn::parse_file(source).expect("prefilter fixture is Rust");
        let arrays = parsed_counted_arrays(&parsed);
        let candidate = fabrig_boundary::may_have_counted_arrays(source);
        assert_eq!(candidate, expected, "{source}");
        assert_eq!(counted_arrays(source), arrays, "{source}");
    }
}

#[test]
fn the_check_reads_tracked_generated_modules_and_skein_codec_fixtures() {
    let scratch = skein_scratch::Scratch::new("codec-arrays");
    let root = scratch.path();
    let tracked = [
        ("one/src/generated/codec.rs", "struct Bad { flags: [bool; 4] }"),
        ("two/src/generated/nested/codec.rs", "fn bad() -> [u32; 2] { [0; 2] }"),
        ("skein/tests/codec/src/every/v1.rs", "struct Bad { flags: [bool; 4] }"),
        ("one/src/generated/fixed.rs", "struct Fixed { bytes: [u8; 32] }"),
        ("one/src/ordinary.rs", "struct Ordinary { flags: [bool; 4] }"),
    ];
    for (path, text) in tracked {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("fixture directories");
        fs::write(path, text).expect("fixture source");
    }
    let status = Command::new("git").arg("-C").arg(root).args(["init", "-q"]).status().expect("fixture repository");
    assert!(status.success());
    let status = Command::new("git").arg("-C").arg(root).args(["add", "."]).status().expect("track fixtures");
    assert!(status.success());
    fs::write(root.join("one/src/generated/untracked.rs"), "struct Untracked { flags: [bool; 4] }")
        .expect("untracked fixture");
    let snapshot = Snapshot::tracked(root).expect("list fixture sources");
    let failures = findings(&snapshot);
    assert_eq!(failures.len(), 3, "{failures:?}");
    for path in tracked.iter().take(3).map(|(path, _)| path) {
        assert!(failures.iter().any(|failure| failure.starts_with(path)), "{path}: {failures:?}");
    }
}

fn scan_invalid_codec_source(bytes: &[u8]) {
    let scratch = skein_scratch::Scratch::new("invalid-codec-source");
    let directory = scratch.path().join("one/src/generated");
    fs::create_dir_all(&directory).expect("fixture directory");
    fs::write(directory.join("invalid.rs"), bytes).expect("fixture source");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture sources");
    let error = try_findings(&snapshot).expect_err("the codec scan must refuse invalid UTF-8");
    assert!(error.contains("invalid.rs: stream did not contain valid UTF-8"), "{error}");
}

#[test]
fn invalid_utf8_with_array_markers_fails() {
    scan_invalid_codec_source(b"[bool; 4] \xff");
}

#[test]
fn invalid_utf8_without_array_markers_fails() {
    scan_invalid_codec_source(b"\xff");
}
