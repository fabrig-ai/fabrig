//! A change's implementer asks its question; the goal answers it by default and the change lands in main.
//!
//! The port of `goal_questions.rs`'s `a_goal_answers_a_question_and_the_change_lands` and `stock_questions.rs`'s
//! `a_stock_goal_starts_a_change_that_relays_and_answers` drops what the kit does not look at: the question's
//! relay through the change (its route, its panel, its taken count), the goal's inbox entries and call replays,
//! the producer's resumed run and its messages, and the merge count.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

#[test]
fn a_goal_answers_its_changes_question_and_the_change_lands() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("May I add the file?"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let change = d.question(asked.to, asked.question);
    assert_eq!(change.words.as_ref(), b"May I add the file?");
    assert_eq!(change.answer.as_deref(), Some(b"Proceed".as_slice()));
}
