//! A proposal made against a settings revision is withdrawn, as stale, when another change makes the next
//! revision first: the run is told the newest, and nothing it proposed is made.
//!
//! The carrier of the world's `asking_chat` test `a_stale_asking_proposal_is_withdrawn`. How the card words it is
//! `temper-client-view-parts`'s (`a_withdrawn_card_says_withdrawn_and_nothing_changes`).
use temper_engine_kit::{Act, D, Who, chat_instructions, deploy};

#[test]
fn an_asking_chats_proposal_is_withdrawn_when_the_settings_move_past_it() {
    let mut d = deploy();
    let chat = d.asking_chat("Let chats wait two seconds");
    let before = d.settings_revision();
    d.next(
        Who::Task(chat),
        Act::Call(vec![D::propose_settings(before, vec![chat_instructions("Wait two seconds.")], "More time")]),
    );
    d.tell(chat, "Go");
    d.run_until_quiet();
    assert_eq!(d.proposals().len(), 1);
    let intervening = d.propose_items(vec![chat_instructions("Wait three seconds.")]);
    assert_eq!(d.accept_owned_proposal(intervening), before + 1);
    assert_eq!(d.heard_decisions(chat), [format!("withdrawn as stale: the newest is {}", before + 1)]);
    assert_eq!(d.settings_revision(), before + 1, "the withdrawn proposal made nothing");
}
