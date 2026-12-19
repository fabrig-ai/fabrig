//! A person closes a chat that was closed meanwhile (from another page): the engine refuses it as an unknown
//! object (the page words it "No visible object with that name"), and the chat stays as it ended.
//!
//! Carries the engine's half of the world's `chat::a_refused_close_stays_in_its_sheet_until_kept`; the sheet
//! that keeps the refusal until Keep it is `temper-client-domain`'s `a_failed_close_keeps_its_fates_and_restarting`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHAT, Duration, Op, deploy};

#[test]
fn a_close_of_a_chat_already_closed_is_refused() {
    let mut d = deploy();
    let owner = d.owner();
    let chat = d.work(&CHAT, Ask::words("Close elsewhere while I consider closing"));
    d.run_until_quiet();
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended), "closed meanwhile");
    let close = Op::Cancel { task: chat, reason: b"Chat closed".as_slice().into(), grace: None };
    let refused = d.try_act_as(owner, Some(1), close).expect_err("the second close is refused");
    assert!(refused.contains("Refusal(Unknown)"), "an ended chat is no object to act on: {refused}");
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended));
}
