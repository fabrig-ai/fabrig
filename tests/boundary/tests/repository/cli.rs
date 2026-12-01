//! The command line's layout, main.rs's size and no features
//! (skein/docs/foundation/cli.md, 2, 3 and 9, checks 1 to 3), and the gate
//! on jig's core access (tools/repository-step/design.md, 3).
//! Every binary is its own package at <tree>/bin/<name>/main.rs, with no
//! library or other binary; its source is at most 30 lines. No member has
//! a feature form. External crates choose features in the root's
//! [workspace.dependencies]; members inherit every external crate.
//! Only test sources and the core's declarations name its test access.
//! Findings are excepted by name until their tree's round or temper's
//! milestone. Exceptions only shrink: an unmatched exception fails too.
//! Metadata, sources and manifest lines the check cannot read fail it.

use std::fs;

use std::process::Command;

use fabrig_boundary::cli::{
    Binary, Exception, binaries, judged, layout_findings, main_findings, manifest_findings, members,
    test_access_findings,
};

const LAYOUT_EXCEPTIONS: &[Exception] = &[
    Exception { what: "forgejo-conformance forgejo-conformance", until: "skein's round" },
    Exception { what: "github-conformance github-conformance", until: "skein's round" },
    Exception { what: "hearth hearth", until: "hearth's round" },
    Exception { what: "jig-test jig-test", until: "jig's round" },
    Exception { what: "skein-codegen skein-codegen", until: "skein's round" },
    Exception { what: "skein-conformance-real inherit_fixture", until: "skein's round" },
    Exception { what: "skein-conformance-real process_fixture", until: "skein's round" },
    Exception { what: "skein-conformance-real signal_sender_fixture", until: "skein's round" },
    Exception { what: "skein-echo-shell skein-echo", until: "skein's round" },
    Exception { what: "skein-fail-stop-tests fail_stop_fixture", until: "skein's round" },
    Exception { what: "skein-io-world io_process_fixture", until: "skein's round" },
    Exception { what: "skein-throwaway-forgejo attached-peer", until: "skein's round" },
    Exception { what: "skein-ui-bundle skein-ui-bundle", until: "skein's round" },
    Exception { what: "skein-ui-example-server skein-ui-example", until: "skein's round" },
    Exception { what: "skein-ui-web-tests harness_fixture", until: "skein's round" },
    Exception { what: "skein-world-tests world_process_fixture", until: "skein's round" },
    Exception { what: "skein-world-tests world_terminal_fixture", until: "skein's round" },
    Exception { what: "smith smith", until: "smith's round" },
    Exception { what: "smith smith-agent", until: "smith's round" },
    Exception { what: "smith-bench smith-bench", until: "smith's round" },
    Exception { what: "smith-bench test-peer", until: "smith's round" },
    Exception { what: "smith-fake-claude fake-claude", until: "smith's round" },
    Exception { what: "smith-fake-claude fake-claude-server", until: "smith's round" },
];
const MAIN_EXCEPTIONS: &[Exception] = &[
    Exception { what: "forgejo-conformance forgejo-conformance", until: "skein's round" },
    Exception { what: "github-conformance github-conformance", until: "skein's round" },
    Exception { what: "hearth hearth", until: "hearth's round" },
    Exception { what: "skein-codegen skein-codegen", until: "skein's round" },
    Exception { what: "skein-conformance-real inherit_fixture", until: "skein's round" },
    Exception { what: "skein-conformance-real signal_sender_fixture", until: "skein's round" },
    Exception { what: "skein-echo-shell skein-echo", until: "skein's round" },
    Exception { what: "skein-fail-stop-tests fail_stop_fixture", until: "skein's round" },
    Exception { what: "skein-ui-bundle skein-ui-bundle", until: "skein's round" },
    Exception { what: "skein-ui-example-server skein-ui-example", until: "skein's round" },
    Exception { what: "skein-ui-web-tests harness_fixture", until: "skein's round" },
    Exception { what: "skein-world-tests world_terminal_fixture", until: "skein's round" },
    Exception { what: "smith smith-agent", until: "smith's round" },
    Exception { what: "smith-bench smith-bench", until: "smith's round" },
    Exception { what: "smith-bench test-peer", until: "smith's round" },
];
const FEATURE_EXCEPTIONS: &[Exception] = &[];

fn workspace_binaries() -> Vec<Binary> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .current_dir(skein_scratch::paths::workspace())
        .output()
        .expect("cargo metadata starts");
    assert!(output.status.success(), "cargo metadata: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    let metadata = String::from_utf8(output.stdout).expect("cargo metadata is UTF-8");
    binaries(&metadata).expect("the workspace's metadata reads")
}

#[test]
fn every_binary_is_a_package_of_its_own() {
    let findings = layout_findings(&workspace_binaries());
    if let Some(failure) = judged("layout", &findings, LAYOUT_EXCEPTIONS) {
        panic!("{failure}");
    }
}

#[test]
fn every_main_is_plumbing() {
    let root = skein_scratch::paths::workspace();
    let findings = main_findings(&workspace_binaries(), |binary| {
        fs::read_to_string(root.join(&binary.path)).map_err(|why| why.to_string())
    })
    .expect("every binary's source is readable");
    if let Some(failure) = judged("main.rs size", &findings, MAIN_EXCEPTIONS) {
        panic!("{failure}");
    }
}

#[test]
fn no_production_source_names_test_access() {
    let root = skein_scratch::paths::workspace();
    // Select candidates from tracked sources before reading their text for word boundaries and line numbers.
    let output = Command::new("git")
        .args(["grep", "-l", "-z", "-F", "test_access", "--", "*.rs"])
        .current_dir(&root)
        .output()
        .expect("search tracked Rust sources");
    assert!(
        output.status.success() || output.status.code() == Some(1),
        "git grep: {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let paths = String::from_utf8(output.stdout).expect("tracked paths are UTF-8");
    let mut findings = Vec::new();
    for path in paths.split_terminator('\0') {
        let source = fs::read_to_string(root.join(path)).unwrap_or_else(|why| panic!("{path}: {why}"));
        findings.extend(test_access_findings(path, &source));
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn no_workspace_crate_has_features() {
    let root = skein_scratch::paths::workspace();
    let source = fs::read_to_string(root.join("Cargo.toml")).expect("the root manifest is readable");
    let mut findings = manifest_findings("Cargo.toml", &source, true).expect("the root's dependencies read");
    for member in members(&source).expect("the root's members read") {
        let manifest = format!("{member}/Cargo.toml");
        let source = fs::read_to_string(root.join(&manifest)).unwrap_or_else(|why| panic!("{manifest}: {why}"));
        findings.extend(manifest_findings(&manifest, &source, false).unwrap_or_else(|why| panic!("{why}")));
    }
    findings.sort();
    if let Some(failure) = judged("no features", &findings, FEATURE_EXCEPTIONS) {
        panic!("{failure}");
    }
}
