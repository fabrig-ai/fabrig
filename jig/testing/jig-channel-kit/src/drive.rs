//! Host commands with no engine input (jig/docs/design/domain/testing.md, 4).
use jig_test_domain::{Event, test_support};

/// Queue an outgoing fleet command in a root decision, so the root's test
/// drive steps it and releases the translated outputs at their journal marks.
pub(crate) fn fleet_command(event: jig_domain_fleet::Event) -> Event {
    test_support::drive(test_support::fleet_input(event))
}
