//! The repository step's sizes checks (tools/repository-step/design.md, 2).

use fabrig_boundary::sizes::{Exception, findings, measure, packages};

const EXCEPTIONS: &[Exception] = &[
    Exception {
        what: "jig-domain-core",
        until: "Core's state grouped into owned parts (jig/docs/development/debt/D003-core-one-object.md), then a split along them",
    },
    Exception {
        what: "temper-engine-domain-forge",
        until: "Domain's state grouped into owned parts (temper/docs/development/debt/D013-forge-one-object.md), then a split along them",
    },
    Exception {
        what: "temper-engine-domain",
        until: "the warm jobs' route and the workers' links move to a crate of their own (temper/docs/design/domain/forge/warm-jobs.md)",
    },
    Exception {
        what: "temper-client-domain",
        until: "the workers page's bases move to a crate of their own (temper/docs/design/client/pages/workers.md)",
    },
    Exception {
        what: "jig-client-protocol-wire client",
        until: "a crate of its own for public (tools/crates/design.md, 5)",
    },
    Exception {
        what: "temper-client-protocol-wire client_wire",
        until: "a crate of its own for public (tools/crates/design.md, 5)",
    },
];

#[test]
fn workspace_libraries_and_families_fit() {
    let snapshot = super::support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let packages = packages(metadata).expect("workspace metadata reads");
    let sizes: Vec<_> = {
        let mut trees = super::support::trees();
        packages.iter().map(|package| measure(snapshot, package, &mut trees)).collect()
    };
    for size in &sizes {
        if size.library > 60_000 {
            eprintln!("{}: {} library lines", size.name, size.library);
        }
        if size.families.len() > 1 {
            for (family, lines) in &size.families {
                if *lines > 20_000 {
                    eprintln!("{} {family}: {lines} family lines", size.name);
                }
            }
        }
    }
    let failures = findings(&sizes, 60_000, 20_000, EXCEPTIONS);
    assert!(failures.is_empty(), "Size findings:\n{}", failures.join("\n"));
}
