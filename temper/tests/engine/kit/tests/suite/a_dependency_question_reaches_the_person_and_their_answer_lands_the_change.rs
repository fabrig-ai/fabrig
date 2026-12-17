//! A change's dependency question reaches the person as a card; their answer lands the change.
//!
//! The port of `judgement.rs`'s `on_as_set_the_chat_asks_by_a_card_and_answers_its_builder` puts a goal in place
//! of the copy chat, so the goal puts the question to its person the way its charter has it: a card, and the
//! question deferred until the card ends. It drops what the kit does not look at: `decided`'s `answers` (only a
//! copy chat's call may carry it), the feedback text, the card's record and need part (asker, reach, path),
//! the builder's own asked row, the copy's started work, and the chat's close.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, NeedKind, Who, deploy};

#[test]
fn a_dependency_question_reaches_the_person_and_their_answer_lands_the_change() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Can I add crc32fast?"));
    d.next(
        Who::Charter("goal"),
        Act::Decide {
            kind: "dependency",
            question: "Add crc32fast as a dependency?",
            options: &["Write our own", "Add crc32fast"],
        },
    );
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(need.words.starts_with(b"Add crc32fast as a dependency?"), "{:?}", String::from_utf8_lossy(&need.words));
    assert!(!matches!(d.task(goal).phase, PhaseLine::Ended), "the goal waits for the person");
    d.answer(need, "Yes, add it");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the change landed");
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let question = d.question(asked.to, asked.question);
    assert_eq!(question.answer.as_deref(), Some(b"Yes, add it".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
