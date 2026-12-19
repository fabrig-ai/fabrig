//! A goal puts a question to its person as a card; the answer given in Needs you ends the card and wakes the
//! goal, who hears it as the card's report.
//!
//! A port of the engine half of `chat_draft.rs`'s `a_goal_asks_its_person_and_the_answer_under_needs_you_wakes_it`;
//! the page that draws the whole question and presses its choice is the client's (`temper-client-view`'s needs
//! tests).
use temper_engine_kit::{Act, Ask, GOAL, Heard, NeedKind, Wanted, Who, Whom, deploy};

#[test]
fn a_goals_card_to_its_person_is_answered_in_needs_you_and_wakes_it() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Ask the person which colour."));
    let words = "Which colour?\n\nSaw: Both colours work.\nChoice: Blue (recommended)\nChoice: Green";
    let card = d.ask_call(Whom::Owner, words, Wanted::Words(4_096));
    d.next(Who::Task(goal), Act::Call(vec![card]));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(String::from_utf8_lossy(&need.words).starts_with("Which colour?"), "{need:?}");
    let asleep = d.runs(goal);
    assert_eq!(d.heard(goal), [], "the goal has heard nothing while the card waits");
    d.answer(need, "Blue");
    d.run_until("the goal is woken", |d| d.runs(goal) > asleep);
    assert_eq!(d.heard(goal), [Heard::Result(need.task)]);
    let card = d.task(need.task);
    assert!(card.done, "the card ended done: {:?}", card.result);
    assert_eq!(card.result.as_deref(), Some(b"Blue".as_slice()), "the card's report is the person's answer");
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
