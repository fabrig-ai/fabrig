//! Every test binary's layer, by rule or by table (tools/tiers/layers.md, 7).

use std::{fs, process::Command};

use fabrig_boundary::layers::findings;

#[test]
fn workspace_binaries_have_layers() {
    let root = skein_scratch::paths::workspace();
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .current_dir(&root)
        .output()
        .expect("cargo metadata starts");
    assert!(output.status.success(), "cargo metadata: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    let metadata = String::from_utf8(output.stdout).expect("cargo metadata is UTF-8");
    let table = fs::read_to_string(root.join("tools/tiers/layers.toml")).expect("the layer table reads");
    let config = fs::read_to_string(root.join(".config/nextest.toml")).expect("the nextest configuration reads");
    let packages = fs::read_to_string(root.join("tools/tiers/packages.toml")).expect("the package map reads");
    let findings = findings(&metadata, &table, &config, &packages).expect("workspace texts read");
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}
