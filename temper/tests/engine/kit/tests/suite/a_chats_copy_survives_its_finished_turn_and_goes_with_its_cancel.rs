//! A chat's copy stays in the forge through the chat's finished turns, as the person left it, and a cancelled chat
//! takes its copy's two refs with it.
//!
//! A port of `work/copies.rs`'s `a_copy_survives_a_finished_turn_and_is_deleted_on_cancel`. The port drops the copy's
//! row and the chat's inbox, its reply count and its tries: it reads the refs' tips in the forge and what the
//! chat's next run was told. That a finished turn parks the chat and spends no try is
//! `an_open_chats_finish_parks_with_its_reply_and_spends_no_try`'s; that its next message wakes the conversation,
//! `a_message_to_a_chat_is_answered_in_its_conversation`'s.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_chats_copy_survives_its_finished_turn_and_goes_with_its_cancel() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    let copy = format!("temper/{chat}/p{chat}");
    let offer = format!("temper/{chat}/o{chat}");
    let tips = (d.tip(copy.as_bytes()), d.tip(offer.as_bytes()));
    assert!(tips.0.is_some() && tips.1.is_some(), "the chat's copy and offer refs exist: {tips:?}");
    assert_eq!(d.runs(chat), 1, "the turn finished");
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "Go on");
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "the next message woke the chat");
    let told = d.told(Who::Task(chat));
    assert_eq!(told.last().map(AsRef::as_ref), Some(b"Go on".as_slice()), "the second turn was told only the message");
    assert_eq!((d.tip(copy.as_bytes()), d.tip(offer.as_bytes())), tips, "the finished turns left the copy as it was");
    d.cancel(chat);
    d.run_until_quiet();
    assert_eq!(d.tip(copy.as_bytes()), None, "the copy ref goes with the chat");
    assert_eq!(d.tip(offer.as_bytes()), None, "the offer ref goes with the chat");
}
