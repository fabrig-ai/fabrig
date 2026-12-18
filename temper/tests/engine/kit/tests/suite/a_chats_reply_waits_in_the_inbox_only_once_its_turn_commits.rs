//! A chat whose run has not yet committed a reply has none waiting in its person's inbox; the committed reply does.
//!
//! Carries the engine's half of the world's `live_text::reply_notification_arrives_off_page_only_after_the_held_turn
//! _commits`; that the page shows held text as provisional is `temper-client-view-work`'s `chat_live_print` tests.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_chats_reply_waits_in_the_inbox_only_once_its_turn_commits() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("What is the answer?"));
    d.next(Who::Task(chat), Act::Wait);
    d.run_until_quiet();
    assert_eq!(d.chats_replied(), [] as [u64; 0], "no reply has committed: nothing waits");
    d.chat_replies(chat, "The answer is forty-two.");
    assert_eq!(d.chats_replied(), [chat], "the committed reply waits");
}
