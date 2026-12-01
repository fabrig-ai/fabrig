//! The repository step's `skein_worlds` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::skein_worlds::{packages, walk, world_edges};

use crate::support::snapshot;

#[test]
fn skein_worlds_are_private_to_their_packages() {
    let snapshot = snapshot();
    let packages = packages(snapshot.metadata().unwrap_or_else(|why| panic!("{why}")));
    for tree in ["skein", "smith", "jig", "temper", "hearth"] {
        assert!(packages.iter().any(|package| package.directory.starts_with(tree)), "metadata reads {tree}");
    }
    let mut failures = world_edges(&packages);
    let walk = walk(snapshot);
    eprintln!("Read {} Rust source files; parsed {} files.", walk.read, walk.parsed);
    failures.extend(walk.failures);
    assert!(
        failures.is_empty(),
        "A world's library is its own (skein/docs/design/testing/layout.md, 1):\n{}",
        failures.join("\n")
    );
}
