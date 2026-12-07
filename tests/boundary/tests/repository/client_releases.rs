//! The client release switch has no shipped callers (temper/docs/design/client/root.md, 1.1).

use fabrig_boundary::client_releases::findings;

use crate::support::snapshot;

const ALLOWED: &str = include_str!("../client_releases.txt");

#[test]
fn only_listed_files_name_the_client_release_switch() {
    let failures = findings(snapshot(), ALLOWED);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
