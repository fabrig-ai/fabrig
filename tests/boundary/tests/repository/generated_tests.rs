//! The repository step's `generated_tests` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::generated_tests::{Exception, library, scan};

const EXCEPTIONS: &[Exception] = &[
    library("jig-client-protocol-wire", "private wire and public-message helpers have library tests"),
    library("jig-protocol-worker-wire", "private wire, translation and spoken helpers have library tests"),
    library("temper-client-protocol-wire", "private wire and public-message helpers have library tests"),
    library("temper-protocol-worker-wire", "private wire and record helpers have library tests"),
    library("smith-charter", "private record helpers have library tests"),
    library("smith-channel", "private kind and record helpers have library tests"),
    library("smith-transcript", "private record helpers have library tests"),
];

#[test]
fn workspace_generated_tests_compile_apart() {
    let snapshot = super::support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let check = scan(snapshot, metadata).expect("workspace metadata reads");
    for finding in check.failures.iter().chain(check.rules.values().flatten()) {
        eprintln!("{finding}");
    }
    let failures = check.finish(EXCEPTIONS);
    assert!(failures.is_empty(), "Generated-test findings:\n{}", failures.join("\n"));
}
