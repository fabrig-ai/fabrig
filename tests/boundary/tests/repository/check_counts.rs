//! The repository step's `check_counts` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::check_counts::findings;

use crate::support::snapshot;

const KIT_FILES: &str = include_str!("../check_counts.txt");

#[test]
fn only_listed_kit_files_use_the_counter() {
    let failures = findings(snapshot(), KIT_FILES);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
