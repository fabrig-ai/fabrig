//! A goal amends its change while the change's question waits for the person: the amendment does not answer
//! it, and the producer, once the person answers, goes on to the amended words and lands.
//! A port of `producer_amendment.rs`'s `an_amendment_keeps_the_producers_question_open_until_its_answer`.
//!
//! The port puts the question to the person as a card, as the goal's charter has it, in place of the original's
//! requester answering by hand. It drops the question rows' `Asked` standing and the producer's open-question
//! record: the question's page shows no answer and the card still waits.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, NeedKind, Who, deploy};

#[test]
fn an_amended_change_keeps_its_producers_question_open_until_answered() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Which heading?"));
    d.next(Who::Charter("goal"), Act::Decide { kind: "dependency", question: "Which heading?", options: &["A", "B"] });
    d.run_until_quiet();
    let [change, ..] = d.children(goal)[..] else { panic!("the goal's change") };
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let (to, question) = (asked.to, asked.question);
    d.amend(change, "Add added.md, under heading B");
    d.run_until_quiet();
    assert_eq!(d.question(to, question).answer, None, "the amendment did not answer");
    let producer = d.children(change)[0];
    assert_eq!(d.runs(producer), 1, "no producer run followed the amendment");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the card still waits: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(!matches!(d.task(goal).phase, PhaseLine::Ended), "the goal waits for the person");
    d.answer(need, "B");
    d.run_until_quiet();
    assert_eq!(d.question(to, question).answer.as_deref(), Some(b"B".as_slice()));
    assert!(
        d.told(Who::Charter("implementer")).iter().any(|words| words.windows(15).any(|w| w == b"under heading B")),
        "the producer read the amended words"
    );
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the change landed");
}
