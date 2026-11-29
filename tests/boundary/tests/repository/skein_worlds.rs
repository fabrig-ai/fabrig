//! The repository step's `skein_worlds` checks (tools/repository-step/design.md, 2).

use std::{fs, path::Path, process::Command};

use fabrig_boundary::skein_worlds::{Walk, packages, walk, world_edges};

fn tracked_walk(root: &Path) -> Walk {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .expect("list tracked sources and manifests");
    assert!(output.status.success(), "git ls-files: {}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    let paths: Vec<_> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|raw| std::str::from_utf8(raw).expect("tracked path is UTF-8"))
        .collect();
    walk(root, &paths, |path| fs::read_to_string(root.join(path)).unwrap_or_else(|why| panic!("{path}: {why}")))
}

#[test]
fn skein_worlds_are_private_to_their_packages() {
    let root = skein_scratch::paths::workspace();
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked", "--offline"])
        .current_dir(&root)
        .output()
        .expect("cargo metadata starts");
    assert!(output.status.success(), "cargo metadata: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    let packages = packages(&String::from_utf8(output.stdout).expect("metadata is UTF-8"));
    for tree in ["skein", "smith", "jig", "temper", "hearth"] {
        assert!(packages.iter().any(|package| package.directory.starts_with(tree)), "metadata reads {tree}");
    }
    let mut failures = world_edges(&packages);
    let walk = tracked_walk(&root);
    eprintln!("Read {} Rust source files; parsed {} files.", walk.read, walk.parsed);
    failures.extend(walk.failures);
    assert!(
        failures.is_empty(),
        "A world's library is its own (skein/docs/design/testing/layout.md, 1):\n{}",
        failures.join("\n")
    );
}
