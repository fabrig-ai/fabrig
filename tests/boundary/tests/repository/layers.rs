//! Every test binary's layer, by rule or by table (tools/tiers/layers.md, 7).

use std::path::Path;

use fabrig_boundary::layers::{READ_BY_TESTS, findings, path_reader_findings};

use crate::support::snapshot;

#[test]
fn workspace_binaries_have_layers() {
    let tree = snapshot();
    let metadata = tree.metadata().unwrap_or_else(|why| panic!("{why}"));
    let table = tree.text(Path::new("tools/tiers/layers.toml")).expect("the layer table reads");
    let config = tree.text(Path::new(".config/nextest.toml")).expect("the nextest configuration reads");
    let packages = tree.text(Path::new("tools/tiers/packages.toml")).expect("the package map reads");
    let findings = findings(metadata, table, config, packages).expect("workspace texts read");
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn every_path_reader_is_a_test_binary() {
    let tree = snapshot();
    let metadata = tree.metadata().unwrap_or_else(|why| panic!("{why}"));
    let declarations = tree.text(Path::new(READ_BY_TESTS)).unwrap_or_else(|why| panic!("{READ_BY_TESTS}: {why}"));
    let findings = path_reader_findings(metadata, declarations).expect("workspace metadata reads");
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}
