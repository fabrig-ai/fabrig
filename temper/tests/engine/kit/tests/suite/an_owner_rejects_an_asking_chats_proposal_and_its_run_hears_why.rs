//! An owner's rejection of an asking chat's proposal changes no setting, and the run hears the owner's reason.
//!
//! The carrier of the world's `asking_chat` tests `an_owner_rejects_a_chats_pending_proposal_under_needs_you` and
//! `a_decision_from_needs_you_reaches_an_open_chats_card`, as to the engine. The card that draws the rejection is
//! `temper-client-view-parts`'s (`a_rejected_card_says_rejected_and_nothing_changes`), and the reason a card sends
//! `temper-client-domain-pages`'s (`settings_rejection_sends_its_reason_without_a_running_choice`).
use temper_engine_kit::{Act, D, Who, chat_instructions, deploy};

#[test]
fn an_owner_rejects_an_asking_chats_proposal_and_its_run_hears_why() {
    let mut d = deploy();
    let chat = d.asking_chat("Let chats wait two seconds");
    let before = d.settings_revision();
    d.next(
        Who::Task(chat),
        Act::Call(vec![D::propose_settings(before, vec![chat_instructions("Wait two seconds.")], "More time")]),
    );
    d.tell(chat, "Go");
    d.run_until_quiet();
    let [proposal] = d.proposals()[..] else { panic!("one proposal: {:?}", d.proposals()) };
    d.reject_settings_proposal(chat, proposal, "Keep chats waiting one second.");
    assert_eq!(d.settings_revision(), before);
    assert_eq!(d.heard_decisions(chat), ["rejected: Keep chats waiting one second."]);
}
