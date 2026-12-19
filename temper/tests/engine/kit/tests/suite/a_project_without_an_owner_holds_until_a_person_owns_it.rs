//! A change that needs an owner's sign-off in a project no person owns is held, saying so, and reaches its person's
//! Needs you; once a person owns the project and the hold is released, the owner is asked and signs.
//! A port of `owner_ask.rs`'s `a_project_without_an_owner_holds_until_a_person_owns_it_and_releases`.
//!
//! The port steps the owner down through the roles page, and has the operator make them the owner again
//! (`own_project`): no maintainer can make an owner on the page. It drops the roster's cut and the exact words of
//! the hold's reason.
use temper_engine_kit::{Ask, CHANGE, NeedKind, Role, deploy_with};

const CI: &str = ".temper/ci.toml";

#[test]
fn a_project_without_an_owner_holds_until_a_person_owns_it() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    d.set_roles(owner, &[(owner, Role::Maintainer)]).expect("the owner steps down");
    let change = d.work(&CHANGE, Ask::words("Small fix").file(CI, "format = 1\n"));
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("no person owns project"), "the hold says no one owns the project: {words}");
    assert!(words.contains("make a person its owner, then release"), "{words}");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the hold reaches Needs you: {needs:?}") };
    assert_eq!((need.kind, need.task), (NeedKind::Escalation, change));
    d.own_project(owner);
    assert!(d.task(change).hold.is_some(), "making an owner alone does not release the hold");
    d.release(change);
    d.run_until_quiet();
    let needs = d.needs();
    let [ask] = needs.as_slice() else { panic!("the owner is asked: {needs:?}") };
    assert_eq!(ask.kind, NeedKind::Card);
    d.sign_off(owner, ask).expect("the owner signs off");
    assert!(d.task(change).done, "the change landed: {:?}", d.task(change).phase);
    d.close();
}
