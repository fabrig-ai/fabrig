//! The repository step's `shared_test_code` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::packages;
use fabrig_boundary::shared_test_code::{Exception, covers, findings, measure};

const EXCEPTIONS: &[Exception] = &[
    // The library's own tests use the samples with the crate's own types; a kit would link a second copy.
    Exception {
        package: "jig-protocol-worker-wire",
        path: "jig/crates/jig-protocol-worker-wire/src/tests/layout_samples.rs",
        until: "the library's tests that use the samples move into a suite, or only one copy is kept (tools/crates/design.md, 3.2)",
    },
    Exception {
        package: "temper-client-shell-terminal",
        path: "temper/crates/temper-client-shell-terminal/tests/support/world.rs",
        until: "its area, when it next works on its library's tests (tools/crates/design.md, 3.2)",
    },
    Exception {
        package: "temper-engine-domain-ways",
        path: "temper/crates/temper-engine-domain-ways/src/tests/invariants.rs",
        until: "its area, when it next works on its library's tests (tools/crates/design.md, 3.2)",
    },
];

#[test]
fn workspace_test_binaries_share_only_excepted_sources() {
    let snapshot = super::support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let packages = packages(metadata).expect("workspace metadata reads");
    let (sharings, read) = {
        let mut trees = super::support::trees();
        let sharings = packages.iter().map(|package| measure(snapshot, package, &mut trees)).collect::<Vec<_>>();
        (sharings, trees.read())
    };
    eprintln!("Read {read} Rust source files.");
    for exception in EXCEPTIONS {
        let count: usize = sharings
            .iter()
            .map(|sharing| sharing.files.keys().filter(|file| covers(exception, sharing, file)).count())
            .sum();
        eprintln!("{}: {}: {count} shared files", exception.package, exception.path);
    }
    let failures = findings(&sharings, EXCEPTIONS);
    assert!(failures.is_empty(), "Shared test code findings:\n{}", failures.join("\n"));
}
