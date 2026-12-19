//! A proposal of the deployment's settings waits for the deployment's owners: a person who holds only a role in
//! the project is refused its decision, and the settings stay as they are until an owner decides.
//!
//! The carrier of the world's `asking_chat` test `a_members_asking_proposal_waits_for_an_owner`, as to the
//! refusal. That a card shows who decides is `temper-client-view-parts`'s (`a_person_who_may_not_accept_sees_who_decides`).
use temper_engine_kit::{Act, D, Decision, Proposer, Role, Who, chat_instructions, deploy};

#[test]
fn a_member_cannot_decide_an_asking_chats_proposal_and_the_owners_can() {
    let mut d = deploy();
    let ada = d.sign_in_person("ada");
    d.give_role(ada, Role::Member);
    let chat = d.asking_chat("Let chats wait two seconds");
    let before = d.settings_revision();
    let item = chat_instructions("Wait two seconds.");
    d.next(Who::Task(chat), Act::Call(vec![D::propose_settings(before, vec![item], "More time")]));
    d.tell(chat, "Go");
    d.run_until_quiet();
    let [proposal] = d.proposals()[..] else { panic!("one proposal: {:?}", d.proposals()) };
    let refused = d.decide_settings(ada, Proposer::Task(chat), proposal, Decision::Accept { moves: false });
    assert!(refused.is_err(), "a member decided the deployment's settings: {refused:?}");
    assert_eq!(d.settings_revision(), before);
    assert_eq!(d.heard_decisions(chat), [] as [String; 0]);
    let owner = d.owner();
    d.decide_settings(owner, Proposer::Task(chat), proposal, Decision::Accept { moves: false })
        .expect("an owner decides");
    assert_eq!(d.settings_revision(), before + 1);
}
