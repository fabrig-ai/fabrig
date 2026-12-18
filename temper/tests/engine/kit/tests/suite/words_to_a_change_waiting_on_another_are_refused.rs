//! A person's words to a change that waits on another are refused: it has no run to hear them, and the one
//! it waits on does not take them in its place.
//! A port of the client world's `task.rs` `a_waiting_delegates_message_is_refused_with_its_reason`.
//!
//! The port tells the refusal the engine gives; the words the page says in its place (no composer, and why)
//! are the client's, in `temper-client-view`'s step tests.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn words_to_a_change_waiting_on_another_are_refused() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("First").file("first.md", "one"));
    d.next(Who::Task(first), Act::Wait);
    d.run_until_quiet();
    let second = d.work(&CHANGE, Ask::words("Second").file("second.md", "two").after(&[first]));
    d.run_until_quiet();
    let refused = d.try_tell(second, "Keep the heading.").expect_err("the words are refused");
    assert!(refused.contains("NotOffered"), "the refusal: {refused}");
    for who in [Who::Task(first), Who::Task(second), Who::Charter("implementer")] {
        let heard = d.told(who);
        assert!(!heard.iter().any(|words| words.as_ref() == b"Keep the heading."), "no run heard the words");
    }
}
