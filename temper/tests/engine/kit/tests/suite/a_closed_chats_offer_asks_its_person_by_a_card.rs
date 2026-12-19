//! A chat's accepted change asks its producer's question of the chat's person by a card once the chat is closed;
//! the person's answer reaches the producer.
//!
//! A port of `work/copies/delegate.rs`'s `a_closed_chats_handover_asks_its_person_by_a_person_task`. The port drops
//! the card's record (its requester, its executor, its revision) and the producer's inbox: it reads the card in
//! Needs you, the question as its page shows it, and the file in main once the change lands.
use temper_engine_kit::{Act, Ask, CHAT, Duration, NeedKind, Who, deploy};

#[test]
fn a_closed_chats_offer_asks_its_person_by_a_card() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.close_chat(chat, Duration::ZERO);
    d.next(Who::Charter("implementer"), Act::Ask("Which behaviour should we keep?"));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    let asked = d.asked()[0];
    let words = format!("Change {change} asks (question {}): Which behaviour should we keep?", asked.question);
    assert_eq!(String::from_utf8_lossy(&need.words), words);
    d.answer(need, "Keep the new behaviour");
    d.run_until_quiet();
    let answer = d.question(asked.to, asked.question).answer;
    assert_eq!(answer.as_deref(), Some(b"Keep the new behaviour".as_slice()));
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
