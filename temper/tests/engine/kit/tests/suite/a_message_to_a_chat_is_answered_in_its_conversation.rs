//! A person's message to an open chat wakes its run; the run's answer joins the conversation, the chat parks idle
//! to wait for the next message, and closing it then starts no turn.
//!
//! Carries the world's `chat::a_message_in_a_chat_is_answered_in_its_conversation`,
//! `chat::prepared_chat_answer_reaches_the_pages_task_watch` and the engine's half of
//! `open_chat::an_open_chat_stays_live_takes_a_second_message_and_is_closed`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn a_message_to_a_chat_is_answered_in_its_conversation() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1);
    assert!(idle(&d.task(chat).phase), "the answered run parks the chat");
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "And then?");
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "the message woke the chat");
    d.chat_replies(chat, "Answered by the run");
    let replies = d.replies(chat);
    assert!(
        replies.iter().any(|reply| String::from_utf8_lossy(reply).contains("Answered by the run")),
        "the conversation keeps the answer: {replies:?}"
    );
    assert!(d.told(Who::Task(chat)).iter().any(|words| words.as_ref() == b"And then?"), "the run read the message");
    d.report_run(chat);
    assert!(idle(&d.task(chat).phase), "the chat waits for its person again");
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended), "closing the parked chat ended it");
    assert_eq!(d.runs(chat), 2, "closing a parked chat starts no turn");
}

fn idle(phase: &PhaseLine) -> bool {
    matches!(phase, PhaseLine::Active(active) if format!("{active:?}") == "Idle")
}
