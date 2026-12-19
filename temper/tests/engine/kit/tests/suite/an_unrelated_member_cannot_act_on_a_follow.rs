//! A follow's queue answers its owner and an owner of its project; a member who is neither is refused in words
//! that name the landing, and the queue stays as it was.
//! A port of `follow_changes.rs`'s `follow_owner_and_project_owner_can_act_but_an_unrelated_member_cannot`.
//!
//! The port drops the swap of the two people's roles: the follow's owner is a member, the deployment's owner owns
//! the project, and a third person is a member of neither's making.
use temper_engine_kit::{Ask, CHANGE, FollowStart, FollowState, OwnerAct, Role, deploy_following};

#[test]
fn an_unrelated_member_cannot_act_on_a_follow() {
    let mut d = deploy_following();
    let owner = d.owner();
    let (ada, eve) = (d.sign_in_person("ada"), d.sign_in_person("eve"));
    d.set_following_roles(owner, &[(owner, Role::Owner), (ada, Role::Member), (eve, Role::Member)]).expect("roster");
    d.offer_follow(ada, FollowStart::Owner, None);
    d.work(&CHANGE, Ask::words("Fix handoff").file("src/handoff.c", "int x;\n"));
    d.run_until_quiet();
    let after = d.follow().queue[0].after;
    let held = |reason: &str| FollowState::HeldByOwner(reason.as_bytes().into());
    d.follow_act(owner, &OwnerAct::Hold(after, "project owner waits")).expect("the project's owner may act");
    assert_eq!(d.follow().queue[0].state, held("project owner waits"));
    d.follow_act(ada, &OwnerAct::Hold(after, "follow owner waits")).expect("the follow's owner may act");
    assert_eq!(d.follow().queue[0].state, held("follow owner waits"));
    let refused = d.follow_act(eve, &OwnerAct::Skip(after, "not mine")).expect_err("a member who owns neither");
    assert!(refused.ends_with("only the follow's owner or an owner of its project may act"), "{refused}");
    assert_eq!(d.follow().queue[0].state, held("follow owner waits"), "the queue stays as it was");
    d.close();
}
