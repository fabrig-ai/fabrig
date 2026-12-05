//! The command line's layout, main.rs's size and no features
//! (skein/docs/foundation/cli.md, 2, 3 and 9, checks 1 to 3), and the gate
//! on jig's core access (tools/repository-step/design.md, 3).
//! A binary is its own package at <tree>/bin/<name>/main.rs, with no
//! library or other binary, and its source is at most 30 lines, unless
//! excepted. No member has a feature form. External crates choose features
//! in the root's [workspace.dependencies]; members inherit every external crate.
//! Only test sources and the core's declarations name its test access.
//! Findings are excepted by name until their tree's round or temper's
//! milestone. The issuer world's four fuzz targets and the HTTP world's three
//! have permanent layout exceptions (skein/docs/foundation/cli.md, 9).
//! An unmatched exception fails the check, except that an unmatched fuzz-target
//! exception passes until the HTTP world's targets are built.
//! Metadata, sources and manifest lines the check cannot read fail it.

use std::path::Path;

use fabrig_boundary::cli::{
    Binary, Exception, FUZZ_TARGET_UNTIL, binaries, judged, layout_findings, main_findings, manifest_findings, members,
    snapshot_test_access_findings,
};

use crate::support::snapshot;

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
    Exception { what: "skein-http-world client", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-http-world events", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-http-world server", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-io-world io_process_fixture", until: "skein's round" },
    Exception { what: "skein-oauth-issuer-world authorize", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-oauth-issuer-world bearer", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-oauth-issuer-world state", until: FUZZ_TARGET_UNTIL },
    Exception { what: "skein-oauth-issuer-world token", until: FUZZ_TARGET_UNTIL },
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
    let metadata = snapshot().metadata().unwrap_or_else(|why| panic!("{why}"));
    binaries(metadata).expect("the workspace's metadata reads")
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
    let tree = snapshot();
    let findings =
        main_findings(&workspace_binaries(), |binary| tree.text(Path::new(&binary.path)).map_err(ToString::to_string))
            .expect("every binary's source is readable");
    if let Some(failure) = judged("main.rs size", &findings, MAIN_EXCEPTIONS) {
        panic!("{failure}");
    }
}

#[test]
fn no_production_source_names_test_access() {
    let findings = snapshot_test_access_findings(snapshot()).unwrap_or_else(|why| panic!("{why}"));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn no_workspace_crate_has_features() {
    let tree = snapshot();
    let source = tree.text(Path::new("Cargo.toml")).expect("the root manifest is readable");
    let mut findings = manifest_findings("Cargo.toml", source, true).expect("the root's dependencies read");
    for member in members(source).expect("the root's members read") {
        let manifest = format!("{member}/Cargo.toml");
        let source = tree.text(Path::new(&manifest)).unwrap_or_else(|why| panic!("{manifest}: {why}"));
        findings.extend(manifest_findings(&manifest, source, false).unwrap_or_else(|why| panic!("{why}")));
    }
    findings.sort();
    if let Some(failure) = judged("no features", &findings, FEATURE_EXCEPTIONS) {
        panic!("{failure}");
    }
}
