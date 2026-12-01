//! The repository step's `fixture_paths` checks (tools/repository-step/design.md, 2).

use std::path::Path;

use fabrig_boundary::{
    fixture_paths::{codec_golden_outside_kept_places, compiled_fixture_path},
    snapshot::{Snapshot, Stored},
};

use crate::support;

fn tracked_source<'a>(snapshot: &'a Snapshot, name: &str) -> Result<&'a str, String> {
    let path = Path::new(name);
    let bytes = match snapshot.stored(path).map_err(|why| format!("{name}: {why}"))? {
        Stored::File(bytes) | Stored::Symlink(bytes) => bytes,
        Stored::Other => snapshot.bytes(path).map_err(|why| format!("{name}: {why}"))?,
    };
    std::str::from_utf8(bytes).map_err(|why| format!("{name}: {why}"))
}

fn writer_findings(snapshot: &Snapshot) -> Result<Vec<&str>, String> {
    let mut offenders = Vec::new();
    for path in snapshot.paths().iter().map(String::as_str) {
        if Path::new(path).extension().is_none_or(|extension| extension != "rs")
            || matches!(
                path,
                "tests/boundary/tests/fixture_paths.rs"
                    | "tests/boundary/src/fixture_paths.rs"
                    | "tests/boundary/tests/repository/fixture_paths.rs"
            )
        {
            continue;
        }
        if compiled_fixture_path(tracked_source(snapshot, path)?) {
            offenders.push(path);
        }
    }
    Ok(offenders)
}

#[test]
fn fixture_writers_find_paths_at_run_time() {
    let offenders = writer_findings(support::snapshot()).unwrap_or_else(|why| panic!("{why}"));
    assert!(
        offenders.is_empty(),
        "Fixture writers must use skein_scratch::paths at run time, not a compiled manifest path:\n{}",
        offenders.join("\n")
    );
}

fn identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn binary_paths(path: &str, source: &str) -> Vec<String> {
    if !source.contains("paths") || !source.contains("binary") {
        return Vec::new();
    }
    scan_binary_paths(path, source)
}

fn scan_binary_paths(path: &str, source: &str) -> Vec<String> {
    let mut offenders = Vec::new();
    for (offset, name) in source.match_indices("paths") {
        let before = &source[..offset];
        if before.ends_with(identifier_char) {
            continue;
        }
        let suffix = source[offset + name.len()..].trim_start();
        if suffix
            .strip_prefix("::")
            .and_then(|rest| rest.trim_start().strip_prefix("binary"))
            .is_some_and(|rest| !rest.starts_with(identifier_char))
        {
            let line = before.matches('\n').count() + 1;
            offenders.push(format!("{path}:{line}"));
        }
    }
    offenders
}

fn kit_findings(snapshot: &Snapshot) -> Result<Vec<String>, String> {
    let mut offenders = Vec::new();
    for path in snapshot.paths().iter().map(String::as_str) {
        if Path::new(path).extension().is_none_or(|extension| extension != "rs")
            || path == "skein/testing/skein-scratch/src/paths.rs"
        {
            continue;
        }
        let mut parts = path.split('/');
        let _tree = parts.next();
        if parts.next() != Some("testing") || parts.nth(1) != Some("src") {
            continue;
        }
        offenders.extend(binary_paths(path, tracked_source(snapshot, path)?));
    }
    Ok(offenders)
}

#[test]
fn kits_find_built_binaries() {
    let offenders = kit_findings(support::snapshot()).unwrap_or_else(|why| panic!("{why}"));
    assert!(
        offenders.is_empty(),
        "Kits must use paths::built(package, name), not paths::binary:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn only_kept_codec_goldens_are_tracked() {
    let offenders: Vec<_> = support::snapshot()
        .paths()
        .iter()
        .map(String::as_str)
        .filter(|path| codec_golden_outside_kept_places(path))
        .collect();
    assert!(
        offenders.is_empty(),
        "Codec golden files belong only in skein/tests/codec/golden:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn binary_path_prefilter_agrees_with_the_full_scan() {
    let path = "fixture.rs";
    for source in [
        "let executable = paths::built(package, name);",
        "let executable = executable::binary(name);",
        "// paths::binary(name)",
        r##"r#"paths :: binary"#"##,
        r#""paths::binary\n""#,
        "let executable = paths\n    :: binary(name);",
        "let other = scratch_paths::binary_cache();",
    ] {
        assert_eq!(binary_paths(path, source), scan_binary_paths(path, source), "{source:?}");
    }
}

#[test]
fn fixture_scans_reject_non_utf8_file_bytes_and_link_text() {
    use std::{
        ffi::OsStr,
        os::unix::{ffi::OsStrExt, fs::symlink},
    };

    let scratch = skein_scratch::Scratch::new("fixture-path-utf8");
    let path = "skein/testing/example/src/fixture.rs";
    let plain = scratch.path().join("plain");
    let candidate = scratch.path().join("candidate");
    let fixture = |root: &Path| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("fixture parent")).expect("make kit source directory");
        file
    };
    // The regular file has neither gate; the link text has both.
    let link = b"SKEIN_CODEGEN_WRITE paths::binary\xff";
    std::fs::write(fixture(&plain), b"\xff").expect("write non-UTF-8 Rust fixture");
    symlink(OsStr::from_bytes(link), fixture(&candidate)).expect("write non-UTF-8 link text");
    for (root, offset) in [(plain, 0), (candidate, link.len() - 1)] {
        let snapshot = Snapshot::walked(&root).expect("list scratch Rust files");
        let error = format!("{path}: invalid utf-8 sequence of 1 bytes from index {offset}");
        assert_eq!(writer_findings(&snapshot), Err(error.clone()));
        assert_eq!(kit_findings(&snapshot), Err(error));
    }
}
