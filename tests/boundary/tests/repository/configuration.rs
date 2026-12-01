//! The configuration file has one reader and vocabulary
//! (temper/docs/design/protocol/configuration/file.md, 8).
use std::path::Path;

use aho_corasick::AhoCorasick;
use fabrig_boundary::snapshot::Snapshot;
use serde_json::Value;

use crate::support;

fn vocabulary() -> AhoCorasick {
    AhoCorasick::new(["temper.toml", "temper.json"]).expect("file-name matcher")
}

fn name_findings(path: &str, source: &str, vocabulary: &AhoCorasick) -> Vec<String> {
    if !source.contains("temper.") {
        return Vec::new();
    }
    scan_names(path, source, vocabulary)
}

fn scan_names(path: &str, source: &str, vocabulary: &AhoCorasick) -> Vec<String> {
    let mut findings = Vec::new();
    for (line, text) in source.lines().enumerate() {
        for found in vocabulary.find_iter(text) {
            findings.push(format!("{path}:{}: {}", line + 1, &text[found.range()]));
        }
    }
    findings
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "match Git's case-sensitive temper/**/*.rs pathspec"
)]
fn source_findings(snapshot: &Snapshot) -> Result<Vec<String>, String> {
    let vocabulary = vocabulary();
    let mut findings = Vec::new();
    for path in snapshot.under("temper") {
        // In Git's `temper/**/*.rs` pathspec, `**` needs the slash after it.
        if !path.ends_with(".rs")
            || !path["temper/".len()..].contains('/')
            || path.starts_with("temper/crates/temper-config-shell/")
        {
            continue;
        }
        let source = snapshot.text(Path::new(path)).map_err(|why| format!("{path}: {why}"))?;
        findings.extend(name_findings(path, source, &vocabulary));
    }
    Ok(findings)
}

#[test]
fn temper_configuration_has_one_boundary() {
    let snapshot = support::snapshot();
    let temper = snapshot.root().join("temper");
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let metadata: Value = serde_json::from_str(metadata).expect("cargo metadata is JSON");
    let mut findings = Vec::new();
    for package in metadata["packages"].as_array().expect("metadata packages") {
        let name = package["name"].as_str().expect("package name");
        let manifest = Path::new(package["manifest_path"].as_str().expect("manifest path"));
        if !manifest.starts_with(&temper) || name == "temper-config-shell" {
            continue;
        }
        // Metadata's dependency array includes normal, build, dev and target dependencies,
        // with the original package name even when the dependency is renamed.
        for dependency in package["dependencies"].as_array().expect("package dependencies") {
            if dependency["name"].as_str().expect("dependency name") == "toml" {
                findings.push(format!("{name}: depends on toml ({})", dependency["kind"]));
            }
        }
    }

    findings.extend(source_findings(snapshot).unwrap_or_else(|why| panic!("{why}")));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn configuration_prefilter_agrees_with_the_full_matcher() {
    let vocabulary = vocabulary();
    let path = "fixture.rs";
    for source in [
        "let name = FILE;",
        "// temper.txt",
        "// temper.toml temper.json",
        r##"r#"temper.json"#"##,
        r#""\"temper.toml\"""#,
        "if temper.json { temper.toml(); }",
    ] {
        assert_eq!(name_findings(path, source, &vocabulary), scan_names(path, source, &vocabulary), "{source:?}");
    }
}

#[test]
fn configuration_scan_rejects_non_utf8_with_or_without_gate_bytes() {
    let path = "temper/crates/vocabulary/.rs";
    for bytes in [b"\xff".as_slice(), b"temper.toml\xff"] {
        let scratch = skein_scratch::Scratch::new("configuration-utf8");
        // Do not decode direct children of `temper/`, or files in the reader crate.
        for name in ["temper/.rs", "temper/crates/temper-config-shell/skip.rs", path] {
            let file = scratch.path().join(name);
            std::fs::create_dir_all(file.parent().expect("fixture parent")).expect("make fixture directory");
            std::fs::write(file, bytes).expect("write non-UTF-8 Rust fixture");
        }
        let snapshot = Snapshot::walked(scratch.path()).expect("list scratch Rust files");
        assert_eq!(source_findings(&snapshot), Err(format!("{path}: stream did not contain valid UTF-8")));
    }
}
