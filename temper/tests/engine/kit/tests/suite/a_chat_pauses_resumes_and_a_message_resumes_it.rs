//! A person pauses an open chat and resumes it; paused again, their message and release resume it and its next
//! run hears the message.
//!
//! Carries the engine's half of the world's `chat::a_chat_pauses_resumes_and_a_message_resumes_it`. What the page
//! sends is `temper-client-domain`'s `stop_sends_one_stop_and_shows_it_pending_until_answered`,
//! `resume_on_a_paused_chat_releases_at_its_hold_revision` and
//! `a_message_to_a_paused_chat_sends_its_words_and_release_together`; what it draws, `temper-client-view`'s
//! `a_paused_chat_says_resume_paused_and_its_hint`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

fn held(d: &mut temper_engine_kit::D, chat: u64) -> bool {
    matches!(d.task(chat).phase, PhaseLine::Held { .. })
}

#[test]
fn a_chat_pauses_resumes_and_a_message_resumes_it() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1);
    d.stop(chat, "Paused from its page");
    d.run_until_quiet();
    assert!(held(&mut d, chat), "the chat is paused");
    d.release(chat);
    d.run_until_quiet();
    assert!(!held(&mut d, chat), "resumed: {:?}", d.task(chat).phase);
    d.stop(chat, "Paused from its page");
    d.run_until_quiet();
    assert!(held(&mut d, chat), "paused again");
    // The page sends the message and the release as one compound: the paused chat takes the words, then goes on.
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "And then?");
    assert!(held(&mut d, chat), "words alone leave it paused");
    d.release(chat);
    d.run_until_quiet();
    assert!(!held(&mut d, chat), "resumed: {:?}", d.task(chat).phase);
    let heard = d.told(Who::Task(chat)).iter().filter(|words| words.as_ref() == b"And then?").count();
    assert_eq!(heard, 1, "the next run heard the message once");
}
