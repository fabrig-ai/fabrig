//! Code finds its paths when it runs (tools/repository-step/design.md, 3).
//! Kits find binaries without the caller's Cargo variables (tools/crates/design.md, 3.2).
//! Codec golden bytes stay with every (skein/docs/design/data/codec/golden.md, 1).

use std::{collections::BTreeSet, path::Path};

use fabrig_boundary::{
    fixture_paths::{build_script_sources, codec_golden_outside_kept_places, compiled_path_findings, tracked_source},
    packages,
    snapshot::Snapshot,
};

use crate::support;

#[test]
fn code_finds_its_paths_when_it_runs() {
    let snapshot = support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let packages = packages(metadata).expect("workspace metadata reads");
    let build_sources = build_script_sources(&mut support::trees(), &packages).unwrap_or_else(|why| panic!("{why}"));
    let offenders = compiled_path_findings(snapshot, &build_sources).unwrap_or_else(|why| panic!("{why}"));
    assert!(offenders.is_empty(), "Code must find its paths when it runs:\n{}", offenders.join("\n"));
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
    // The regular file has neither prefilter; the link text has both.
    let link = b"env! paths::binary\xff";
    std::fs::write(fixture(&plain), b"\xff").expect("write non-UTF-8 Rust fixture");
    symlink(OsStr::from_bytes(link), fixture(&candidate)).expect("write non-UTF-8 link text");
    for (root, offset) in [(plain, 0), (candidate, link.len() - 1)] {
        let snapshot = Snapshot::walked(&root).expect("list scratch Rust files");
        let error = format!("{path}: invalid utf-8 sequence of 1 bytes from index {offset}");
        assert_eq!(compiled_path_findings(&snapshot, &BTreeSet::new()), Err(error.clone()));
        assert_eq!(kit_findings(&snapshot), Err(error));
    }
}
