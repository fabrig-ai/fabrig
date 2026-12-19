//! A member's proposal for more spend on their task waits for a maintainer; the member takes it back, and the
//! maintainer is told by whom and how it ended, the task keeping its allowance.
//!
//! A port of the engine's half of the client world's
//! `inbox_observation::an_owner_withdraws_their_amendment_of_another_partys_task_from_its_card`. The port drops
//! the proposal's card, its Withdraw button and the confirmation (step tests of `temper-client-view`) and the
//! second owner and the move of the task: it reads the task's budget and what deciding the withdrawn proposal answers.
use temper_engine_kit::{Ask, CHAT, Decided, Role, deploy_with};

#[test]
fn a_member_withdraws_their_proposal_and_it_can_no_longer_be_decided() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let (max, mia) = (d.sign_in_person("max"), d.sign_in_person("mia"));
    d.set_roles(owner, &[(owner, Role::Owner), (max, Role::Maintainer), (mia, Role::Member)]).expect("the roster");
    d.limit_role_spend(2, 100);
    let chat = d.try_work_as(mia, &CHAT, Ask::words("hello")).expect("a member starts a chat");
    let proposal = d.propose_spend(mia, chat, 150).expect("the member proposes more spend");
    assert_eq!(d.withdraw_proposal(mia, proposal), Ok(proposal), "the proposer takes it back");
    let told = d.decide_party_proposal(max, mia, proposal, None).expect("the maintainer is told how it ended");
    assert_eq!(told, Decided { by: mia.party, accepted: false }, "the proposer took it back, nobody accepted it");
    assert_eq!(d.task(chat).budget, 100, "the task keeps its allowance");
    assert!(d.withdraw_proposal(mia, proposal).is_err(), "it is withdrawn once");
}
