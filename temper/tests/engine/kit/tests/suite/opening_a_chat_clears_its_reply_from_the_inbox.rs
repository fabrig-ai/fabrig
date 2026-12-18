//! A chat's reply waits unread in its person's inbox until they open the chat; opening marks it seen and clears it.
//!
//! Carries the world's `chat::opening_a_chat_clears_its_reply_from_the_engines_inbox`; that the page marks the
//! reply on opening is `temper-client-domain`'s `a_chats_first_loaded_page_is_seen_automatically`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn opening_a_chat_clears_its_reply_from_the_inbox() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "Answer me");
    d.run_until_quiet();
    d.chat_replies(chat, "reply");
    assert_eq!(d.chats_replied(), [chat], "the reply waits in the inbox");
    d.chat_opened(chat, 1);
    assert_eq!(d.chats_replied(), [] as [u64; 0], "opening the chat cleared it");
}
