//! Only the kits can record checks (`skein/docs/design/testing/checks.md`, 1).

use std::{fs, os::unix::fs::symlink, process::Command};

use fabrig_boundary::{
    check_counts::{finding, findings, reference_line, try_findings},
    identifier_line,
    snapshot::Snapshot,
};
use skein_scratch::Scratch;

#[test]
fn direct_and_imported_uses_are_reserved_to_helpers() {
    let path = "tree/tests/suite.rs";
    for source in [
        "#[test] fn story() { skein_checks :: count(\"seed\", 1); }",
        "use ::skein_checks::{count as record}; #[test] fn story() { record(\"seed\", 1); }",
        "extern crate skein_checks as checks; #[test] fn story() { checks::count(\"seed\", 1); }",
    ] {
        let line = reference_line(source).expect("the counter reference is found");
        assert_eq!(
            finding(path, line, source, false).as_deref(),
            Some("tree/tests/suite.rs:1: only listed kit files may use skein_checks")
        );
        assert!(finding(path, line, source, true).is_some(), "a listed file cannot count for its own test");
    }
    let helper = "fn run() { skein_checks::count(\"seed\", 1); }";
    assert_eq!(finding(path, reference_line(helper).expect("the counter reference is found"), helper, true), None);
    assert_eq!(reference_line("// skein_checks::count\nconst EXAMPLE: &str = \"skein_checks\";"), None);
}

#[test]
fn counter_byte_filter_agrees_with_the_token_scan_of_regular_files() {
    let scratch = Scratch::new("check-counts");
    let root = scratch.path();
    let files = [
        ("code.rs", "\nfn run() { skein_checks::count(\"seed\", 1); }"),
        ("comment.rs", "// skein_checks::count"),
        ("empty.rs", "fn main() {}"),
        ("escaped.rs", r#"const TEXT: &str = "\"skein_checks\"";"#),
        ("escaped_name.rs", r#"const TEXT: &str = "skein_chec\x6bs";"#),
        ("raw.rs", r##"const TEXT: &str = r#"skein_checks::count"#;"##),
    ];
    for (path, text) in files {
        fs::write(root.join(path), text).expect("fixture source");
    }
    fs::write(root.join("skein_checks.txt"), files[0].1).expect("symlink target");
    symlink("skein_checks.txt", root.join("link.rs")).expect("fixture symlink");
    for args in [&["init", "-q"][..], &["add", "."]] {
        assert!(Command::new("git").args(args).current_dir(root).status().expect("track fixtures").success());
    }
    let snapshot = Snapshot::tracked(root).expect("list fixture sources");
    fs::write(root.join("untracked.rs"), files[0].1).expect("untracked Rust");
    let mut unfiltered: Vec<_> = files
        .into_iter()
        .filter_map(|(path, source)| {
            let line = identifier_line(source, "skein_checks")?;
            finding(path, line, source, false)
        })
        .collect();
    unfiltered.push("comment.rs: listed kit file has no counter use".to_owned());
    assert_eq!(unfiltered.len(), 2);
    assert_eq!(findings(&snapshot, "comment.rs\n"), unfiltered);
}

fn scan_invalid_counter_source(bytes: &[u8]) {
    let scratch = Scratch::new("invalid-counter-source");
    fs::write(scratch.path().join("invalid.rs"), bytes).expect("fixture source");
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture sources");
    let error = try_findings(&snapshot, "").expect_err("the counter scan must refuse invalid UTF-8");
    assert!(error.contains("invalid.rs: stream did not contain valid UTF-8"), "{error}");
}

#[test]
fn invalid_utf8_with_a_counter_marker_fails() {
    scan_invalid_counter_source(b"skein_checks \xff");
}

#[test]
fn invalid_utf8_without_a_counter_marker_fails() {
    scan_invalid_counter_source(b"\xff");
}
