//! The repository step's `schema_texts` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::schema_texts::findings;

use crate::support::snapshot;

#[test]
fn each_current_schema_text_is_embedded_once_by_its_owner() {
    let failures = findings(snapshot());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
