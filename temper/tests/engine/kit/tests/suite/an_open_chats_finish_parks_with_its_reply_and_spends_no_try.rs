//! An open chat's run replies and finishes: the chat parks with its reply kept, and no try is spent, so time
//! passing wakes nothing and ends nothing.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn an_open_chats_finish_parks_with_its_reply_and_spends_no_try() {
    let mut d = deploy();
    d.next(Who::Charter("chat"), Act::Wait);
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    d.chat_replies(chat, "Here is my reply");
    d.report_run(chat);
    d.pass(Duration::from_secs(24 * 60 * 60));
    let view = d.task(chat);
    assert!(matches!(view.phase, PhaseLine::Active(_)), "the chat waits for its person: {:?}", view.phase);
    assert_eq!(view.result, None, "the finish is not a result");
    assert_eq!(d.runs(chat), 1, "no retry woke it");
    assert_eq!(d.replies(chat), [b"Here is my reply".as_slice().into()]);
}
