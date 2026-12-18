//! The sample variant of a first repository adds its hello and test, in order, and the sample's workflow.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn a_sample_first_repository_adds_its_hello_and_test_in_order_beside_the_samples_workflow() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None);
    assert_eq!(d.set_up_first(forge, "work", "hello", false, true), SetUpAnswer::SettingUp);
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }), "{:?}", d.forge(forge).ended);
    assert_eq!(d.forgejo_added("work/hello"), ["README.md", "hello", "test.sh", ".forgejo/workflows/ci.yml"]);
}
