//! Every test binary's layer, by rule or by table (tools/tiers/layers.md, 7).

use std::path::Path;

use fabrig_boundary::layers::findings;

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
