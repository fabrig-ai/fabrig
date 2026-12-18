//! Two maintainers decide one proposal; the first decides it, and the second is told who decided it and how.
//!
//! A port of `root_routes.rs`'s `two_maintainers_decide_one_proposal_and_the_second_is_told_by_whom_and_how`. The
//! port drops the decision's stored row: the second maintainer's answer names the first and the acceptance.
use temper_engine_kit::{Ask, CHAT, Role, deploy_with};

#[test]
fn two_maintainers_decide_one_proposal_and_the_second_is_told_by_whom_and_how() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let (max, ida, mia) = (d.sign_in_person("max"), d.sign_in_person("ida"), d.sign_in_person("mia"));
    let roster = [(owner, Role::Owner), (max, Role::Maintainer), (ida, Role::Maintainer), (mia, Role::Member)];
    d.set_roles(owner, &roster).expect("the roster");
    d.limit_role_spend(2, 100);
    let chat = d.try_work_as(mia, &CHAT, Ask::words("hello")).expect("a member starts a chat");
    let proposal = d.propose_spend(mia, chat, 150).expect("the member proposes more spend");
    assert!(d.decide_proposal(max, mia, proposal, None).expect("the first decides").accepted);
    let told = d.decide_proposal(ida, mia, proposal, Some("too late")).expect("the second is answered");
    assert_eq!((told.by, told.accepted), (max.party, true), "the second is told the first accepted it");
    assert!(d.task(chat).budget > 100, "the later rejection did not undo the acceptance");
}
