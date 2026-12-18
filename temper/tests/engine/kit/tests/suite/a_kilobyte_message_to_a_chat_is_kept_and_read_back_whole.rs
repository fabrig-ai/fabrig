//! A paragraph a person sends to a chat reaches its run whole and is read back whole from its activity.
//!
//! A port of `composer.rs`'s `a_paragraph_pasted_into_a_chat_reads_back`; the composer that takes the paste and
//! holds it past a bound is the client's (`temper-client-domain`'s chat tests, `temper-client-view`'s chat tests).
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_kilobyte_message_to_a_chat_is_kept_and_read_back_whole() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    let words = "p".repeat(1024);
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, &words);
    d.run_until_quiet();
    assert!(d.told(Who::Task(chat)).iter().any(|heard| heard.as_ref() == words.as_bytes()), "the run heard it whole");
    let read = d.activity_words(chat);
    assert!(read.iter().any(|line| line.as_ref() == words.as_bytes()), "the activity holds the paragraph whole");
}
