//! The repository step's reads check (tools/repository-step/design.md, 4).

use std::path::Path;

use fabrig_boundary::{
    packages,
    reads::{COUNTS_FILE, findings},
};

use crate::support;

#[test]
fn each_package_reads_outside_as_recorded() {
    let snapshot = support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let members = packages(metadata).expect("workspace members read");
    let recorded = snapshot.text(Path::new(COUNTS_FILE)).expect("outside reads counts file reads");
    let failures = findings(snapshot, &members, recorded).expect("outside reads scan");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
