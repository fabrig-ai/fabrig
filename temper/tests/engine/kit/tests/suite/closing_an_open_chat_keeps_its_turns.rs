//! A person closes a parked open chat: it ends cancelled, in their words, and the turns it said are kept.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn closing_an_open_chat_keeps_its_turns() {
    let mut d = deploy();
    d.next(Who::Charter("chat"), Act::Wait);
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    d.chat_replies(chat, "Here is my reply");
    d.report_run(chat);
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    let view = d.task(chat);
    assert!(matches!(view.phase, PhaseLine::Ended), "the chat ended: {:?}", view.phase);
    assert!(!view.done, "a closed chat is cancelled, not done");
    assert_eq!(view.result.as_deref(), Some(b"End the chat".as_slice()));
    assert_eq!(d.replies(chat), [b"Here is my reply".as_slice().into()]);
}
