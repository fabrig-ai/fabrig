//! Words sent to a chat parked after its report wake it: its next run hears them.
//! A port of `root_routes.rs`'s `words_to_a_parked_chat_wake_it`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn words_to_a_parked_chat_wake_it() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1);
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "And one more thing");
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "the words woke the chat");
    assert!(d.told(Who::Task(chat)).iter().any(|words| words.as_ref() == b"And one more thing"));
}
