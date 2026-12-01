//! The repository step's `codec_impls` checks (tools/repository-step/design.md, 2).

use std::path::Path;

use fabrig_boundary::{codec_impls::findings, snapshot::Snapshot};

use crate::support;

#[expect(clippy::case_sensitive_file_extension_comparisons, reason = "match Git's case-sensitive *.rs pathspec")]
fn source_findings(snapshot: &Snapshot) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();
    for path in snapshot.paths().iter().filter(|path| path.ends_with(".rs")) {
        let source = snapshot.text(Path::new(path)).map_err(|why| format!("{path}: {why}"))?;
        failures.extend(findings(path, source));
    }
    Ok(failures)
}

#[test]
fn codec_traits_are_implemented_only_by_the_codec_crate_and_generated_code() {
    let failures = source_findings(support::snapshot()).unwrap_or_else(|why| panic!("{why}"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn codec_scan_rejects_non_utf8_with_or_without_gate_bytes() {
    // A name ending in `.rs` need not have an extension according to Path.
    let path = ".rs";
    for bytes in [b"\xff".as_slice(), b"impl Record\xff"] {
        let scratch = skein_scratch::Scratch::new("codec-impl-utf8");
        std::fs::write(scratch.path().join(path), bytes).expect("write non-UTF-8 Rust fixture");
        let snapshot = Snapshot::walked(scratch.path()).expect("list scratch Rust files");
        assert_eq!(source_findings(&snapshot), Err(format!("{path}: stream did not contain valid UTF-8")));
    }
}
