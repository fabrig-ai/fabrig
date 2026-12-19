//! A copy chat judges its builder's question and makes a card of it for its person; the person closes the chat
//! instead of answering. The card is cancelled and the builder's own question waits for the person in Needs you,
//! where their answer reaches the builder.
//!
//! A port of `work/copies/delegate/judgement.rs`'s `closing_a_copy_cancels_the_card_and_passes_the_original_question_to_its_person`.
//! The port drops the card's record, the commit that erased it and the copy's closed state: it reads Needs you
//! before and after the close, the question as its page shows it, and the file in main once the change lands.
use temper_engine_kit::{Act, Ask, CHAT, Duration, NeedKind, Who, deploy};

#[test]
fn closing_a_copy_passes_its_open_question_to_its_person() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.run_until_quiet();
    d.next(Who::Charter("implementer"), Act::Ask("Which behaviour should we keep?"));
    let decide = Act::Decide { kind: "implementation", question: "Which behaviour?", options: &["Small", "Broad"] };
    d.next(Who::Charter("chat"), decide);
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    let needs = d.needs();
    let [card] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(card.kind, NeedKind::Card, "the chat asks its person by a card");
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Question, "the closed chat's card is gone: {needs:?}");
    let asked = d.asked()[0];
    assert_eq!(need.task, change, "the question is the change's");
    assert_eq!(String::from_utf8_lossy(&need.words), "Which behaviour should we keep?");
    d.answer(need, "Keep the new behaviour");
    d.run_until_quiet();
    let answer = d.question(asked.to, asked.question).answer;
    assert_eq!(answer.as_deref(), Some(b"Keep the new behaviour".as_slice()));
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
