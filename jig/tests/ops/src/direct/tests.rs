//! The host's codec consumes the assignment after journal release.
use super::{Driver, Encoder, conformance, core, host, root};
use jig_domain_tasks as tasks;

const SEED: u64 = 17;

#[test]
fn a_committed_chat_assignment_leaves_with_its_encoded_charter() {
    let mut driver = Driver::started(SEED);
    driver.request_chat();
    driver.settle();
    assert!(driver.assignment.is_some(), "the committed assignment leaves for its worker");
    assert!(
        driver
            .agent_requests
            .iter()
            .any(|output| { matches!(output, host::ToAgent::Start { start, .. } if !start.charter.is_empty()) }),
        "the durable assignment carries its encoded charter"
    );
}

#[test]
fn an_unencodable_charter_ends_the_claimed_attempt_as_invalid() {
    let mut driver = Driver::started_with_store(SEED);
    let (mut configuration, limits) = conformance::config::root(SEED);
    // Leave the engine's charter room unchanged; the wire codec cannot name the endpoint.
    configuration.charter_endpoints = Box::new([]);
    driver.encoder = Encoder::new(&configuration, &limits);
    driver.request_chat();
    driver.settle();
    assert!(driver.assignment.is_none(), "an unencodable charter never reaches an agent");
    let (_, store) = driver.committed_store.as_ref().expect("durable mirror");
    let row = store
        .rows
        .values()
        .find_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record {
                Some(row)
            } else {
                None
            }
        })
        .expect("claimed chat");
    assert!(row.attempt > 0, "a charter encoding error does not refuse the preparation");
    assert_eq!(row.tries().invalid, 1);
    assert_eq!(row.run().expect("hosted fixture").refusals, 0);
}
