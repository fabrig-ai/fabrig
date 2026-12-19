//! A member who asks for more spend on their task than their role allows makes a proposal; the task keeps its
//! allowance until a maintainer accepts it.
//!
//! A port of `root_routes.rs`'s `a_members_wider_amendment_waits_for_a_maintainer_to_accept`. The port drops the
//! proposal's rows and the reply tokens: it reads the task's budget before and after the decision.
use temper_engine_kit::{Ask, CHAT, Role, deploy_with};

#[test]
fn a_members_wider_amendment_waits_for_a_maintainer_to_accept() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let (max, mia) = (d.sign_in_person("max"), d.sign_in_person("mia"));
    d.set_roles(owner, &[(owner, Role::Owner), (max, Role::Maintainer), (mia, Role::Member)]).expect("the roster");

    d.limit_role_spend(2, 100);
    let chat = d.try_work_as(mia, &CHAT, Ask::words("hello")).expect("a member starts a chat");
    let proposal = d.propose_spend(mia, chat, 150).expect("the member proposes more spend");
    assert_eq!(d.task(chat).budget, 100, "the proposal changes nothing until it is decided");
    let decided = d.decide_party_proposal(max, mia, proposal, None).expect("a maintainer decides");
    assert!(decided.accepted && decided.by == max.party, "the maintainer accepted it: {decided:?}");
    assert!(d.task(chat).budget > 100, "the accepted amendment widens the task: {}", d.task(chat).budget);
}
