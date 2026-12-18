//! A question one of a goal's changes asks reaches the goal, and the goal's answer reaches the producer that
//! asked; the goal's other change lands as it did, and both files reach main.
//!
//! A port of `goal_questions.rs`'s `an_escalated_question_reaches_the_goal_and_its_answer_the_producer`. The port
//! drops the second change's start after the first lands (the kit's goal starts one change for each file at
//! once), the panel's stands, the goal's inbox, and the merge and branch counts: it reads the question and its
//! answer, and the files in main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

#[test]
fn an_escalated_question_reaches_the_goal_and_its_answer_the_producer() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add two files").file("a.md", "A").file("b.md", "B"));
    d.next(Who::Charter("implementer"), Act::Ask("Which behavior should hold?"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let question = d.question(asked.to, asked.question);
    assert_eq!(question.words.as_ref(), b"Which behavior should hold?");
    assert_eq!(question.answer.as_deref(), Some(b"Proceed".as_slice()), "the goal's answer reached the producer");
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"A".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"B".as_slice()));
}
