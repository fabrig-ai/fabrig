//! The sign-off ask of a change is put to the owner role; one owner takes it and hands it back, another takes it
//! and signs, and the change lands.
//!
//! A port of `root_routes.rs`'s `a_person_task_addressed_to_a_role_taken_by_one_handed_back_answered_by_another`.
//! The port drops the verdict contract and the reads of who holds the card: it reads that the second owner's
//! answer is taken and lands the change.
use temper_engine_kit::{Ask, CHANGE, Role, deploy_with};

#[test]
fn a_card_taken_and_handed_back_is_answered_by_another_of_its_role() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let first = d.owner();
    let second = d.sign_in_person("second");
    d.set_roles(first, &[(first, Role::Owner), (second, Role::Owner)]).expect("the roster");
    let change = d.work(&CHANGE, Ask::words("Small fix").file(".temper/ci.toml", "format = 1\n# Keep the gates.\n"));
    d.run_until_quiet();
    let needs = d.needs();
    let [ask] = needs.as_slice() else { panic!("one ask in Needs you: {needs:?}") };
    d.take_ask(first, ask).expect("the first owner takes the ask");
    d.hand_back(first, ask).expect("and hands it back");
    d.take_ask(second, ask).expect("the second owner takes it");
    d.sign_off_as(second, ask).expect("and signs it off");
    d.run_until_quiet();
    assert!(d.task(change).done, "the change landed on the second's sign-off: {:?}", d.task(change).phase);
}
