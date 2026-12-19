//! Words sent to a chat parked after its report wake it: its next run hears them.
//!
//! The chat parks after its first run with no reply of its own, so the story shows the wake alone; the replies
//! a woken run keeps are `a_persons_words_wake_a_parked_open_chat_once`'s.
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
