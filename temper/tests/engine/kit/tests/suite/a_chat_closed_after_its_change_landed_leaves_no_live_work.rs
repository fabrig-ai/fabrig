//! A chat's accepted change lands; its person then closes the chat, which ends with it and leaves nothing live.
//!
//! Carries the world's `chat::a_chat_lands_its_accepted_change_offer_and_closes_in_your_chats`: the offer's
//! accepting and landing are `a_chats_change_offer_is_accepted_and_lands`; the card of the running and landed
//! change is `temper-client-view`'s `delegation::a_running_change_shows_its_card_after_the_conversation_once_its_call_has_left`
//! and `a_landed_change_shows_its_card_at_its_result_once_its_call_has_left`, and the closed row in the chats list its
//! `chats::browser_chats_put_personal_waits_first_and_keep_closed_by_end_time`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn a_chat_closed_after_its_change_landed_leaves_no_live_work() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Add CSV export").file("export.csv", "a,b"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Export the table as CSV" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change landed: {:?}", d.task(change).result);
    d.close_chat_within(chat, Duration::ZERO); // its change ended, so there is none to take over
    d.run_until_quiet();
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended), "closing ended the chat");
    assert_eq!(d.live_work(), [] as [u64; 0], "no live work remains");
}
