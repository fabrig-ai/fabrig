//! The repository step's `codec_impls` checks (tools/repository-step/design.md, 2).

use std::{fs, process::Command};

use fabrig_boundary::codec_impls::findings;

#[test]
fn codec_traits_are_implemented_only_by_the_codec_crate_and_generated_code() {
    let root = skein_scratch::paths::workspace();
    let output = Command::new("git")
        .args(["ls-files", "-z", "--", "*.rs"])
        .current_dir(&root)
        .output()
        .expect("list tracked Rust files");
    assert!(output.status.success(), "git ls-files: {}", String::from_utf8_lossy(&output.stderr));
    let mut failures = Vec::new();
    for raw in output.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
        let path = std::str::from_utf8(raw).expect("UTF-8 tracked path");
        let source = fs::read_to_string(root.join(path)).unwrap_or_else(|why| panic!("{path}: {why}"));
        failures.extend(findings(path, &source));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
