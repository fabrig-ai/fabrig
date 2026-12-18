//! A chat whose runs keep failing is held and reaches its person's Needs you; their release lifts the hold and
//! the chat runs again.
//!
//! A port of the engine's half of the client world's `inbox::a_held_chats_escalation_released_from_the_inbox`.
//! The port drops the inbox page's Release button and its confirmation (step tests of `temper-client-view`) and
//! the request the press sends (a step test of `temper-client-domain`): it reads the hold in Needs you, and
//! the chat's runs before and after the release.
use temper_engine_kit::{Act, Ask, CHAT, NeedKind, Who, deploy};

#[test]
fn a_held_chat_released_from_needs_runs_again() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hold this chat"));
    // Four runs end failed, the tries a chat has, and the fifth is the release's.
    for _ in 0..4 {
        d.next(Who::Task(chat), Act::Crash);
    }
    d.run_until("the chat is held", |d| d.task(chat).hold.is_some());
    let hold = d.task(chat).hold.expect("the chat is held");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!((need.kind, need.task), (NeedKind::Escalation, chat));
    assert_eq!(need.words, hold, "the need carries the hold's words");
    let runs = d.runs(chat);
    d.release(chat);
    d.run_until_quiet();
    assert!(d.task(chat).hold.is_none(), "the release lifted the hold");
    assert!(d.runs(chat) > runs, "the chat ran again: {} runs after {runs}", d.runs(chat));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
