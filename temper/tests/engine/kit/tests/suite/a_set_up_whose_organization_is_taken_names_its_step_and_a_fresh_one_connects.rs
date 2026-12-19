//! A set up whose first repository cannot be created names the step it stopped at and keeps the forge offered: a
//! fresh set up with another organization connects it.
use temper_engine_kit::{Connection, CreateStep, FirstState, deploy};

#[test]
fn a_set_up_whose_organization_is_taken_names_its_step_and_a_fresh_one_connects() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    d.forgejo_user("work", false);
    d.set_up_first(forge, "work", "hello", false, false);
    assert!(matches!(d.forge(forge).connection, Connection::SetUpFailed { .. }), "the forge says the set up failed");
    let row = d.forge(forge).first.expect("the failed intent stays visible");
    assert_eq!((row.full.as_str(), row.state), ("work/hello", FirstState::Failed { step: CreateStep::Org }));
    d.set_up_first(forge, "other", "hello", false, false);
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }), "a fresh set up is allowed");
    assert!(d.forgejo_has("other/hello") && !d.forgejo_has("work/hello"));
}
