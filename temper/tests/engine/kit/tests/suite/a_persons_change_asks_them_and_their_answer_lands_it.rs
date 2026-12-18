//! A person's change puts its producer's question to them as a card; their answer lands the change. A cancelled
//! card answers nothing, and a waiting card is the only thing Needs you holds.
//!
//! A port of `questions/person.rs`'s `a_persons_change_relays_their_answer_to_its_producer`,
//! `a_cancelled_card_relays_no_answer_to_its_producer` and `a_waiting_change_card_is_the_persons_only_need`.
//! The port drops the card's record (its link to the asker, its report contract, its revision), the relay's route
//! and the producer's tool families, the producer's inbox and its resumed run, and the person's inbox rows: it
//! reads the card in Needs you, and the question and the file as their pages show them.
use temper_engine_kit::{Act, Ask, CHANGE, Duration, NeedKind, Who, deploy};

#[test]
fn a_persons_change_asks_them_and_their_answer_lands_it() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Which file?\nChoice: a (recommended)\nChoice: b"));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    let asked = d.asked()[0];
    let words =
        format!("Change {change} asks (question {}): Which file?\nChoice: a (recommended)\nChoice: b", asked.question);
    assert_eq!(String::from_utf8_lossy(&need.words), words);
    d.answer(need, "Use b");
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.question(asked.to, asked.question).answer.as_deref(), Some(b"Use b".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}

#[test]
fn a_cancelled_card_answers_nothing() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Which file?"));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    d.cancel_card(need, "No answer");
    d.run_until_quiet();
    let asked = d.asked()[0];
    let answer = d.question(asked.to, asked.question).answer;
    assert_eq!(answer.as_deref(), Some(b"The change's person gave no answer.".as_slice()));
    assert_eq!(d.needs(), [], "the cancelled card is gone from Needs you");
    assert!(d.task(change).done, "the change went on: {:?}", d.task(change).result);
}

#[test]
fn a_waiting_changes_card_is_the_persons_only_need() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Which file?"));
    d.run_until_quiet();
    let wait = d.world().env.limits.waits.question;
    d.pass(wait.saturating_add(Duration::from_secs(1)));
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the card is the only need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(!matches!(d.task(change).phase, jig_domain_core::documents::PhaseLine::Ended));
}
