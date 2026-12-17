//! A chat's run reports and the chat waits for its person.
//!
//! A chat is a finite conversation: a finish parks its attempt, and only its person's close ends it, cancelled.
//! So the story ends at the chat idle, its run's report spent, not at the chat done.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHAT, deploy};

#[test]
fn a_chat_reports() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    let view = d.task(chat);
    assert!(matches!(view.phase, PhaseLine::Active(_)), "the chat waits for its person: {:?}", view.phase);
    assert_eq!(view.result, None);
    assert_eq!(view.spent, 5, "the run reported");
}
