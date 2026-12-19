//! A home rule that asks an owner's approval of a goal change's landing puts it to them as a card in Needs you:
//! their approval lands the change, and their decline makes a repair and asks again at the repaired head.
//! A port of `direct_gates.rs`'s `a_direct_rule_declined_in_temper_repairs_with_the_words`.
//!
//! The port drops the card's address and words, the kept decline and the repair's brief, which carries the
//! decline's words. It keeps what the person does: the card in Needs you, their answer, and what the change then
//! does. `a_direct_person_gate_passes_or_holds_on_its_answer` stays: it makes its person gate by editing the
//! saved row, which no way's gates can do, so no story reaches it.
use temper_engine_kit::{Ask, GOAL, NeedKind, deploy};

const OWNER_SIGNS: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = false
approvals = [{ role = 0, people = 1, freshness = "clean" }]
"#;

#[test]
fn a_direct_landing_waits_for_an_owners_approval_and_a_decline_repairs() {
    const WORDS: &str = "Keep the old input supported.";
    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", OWNER_SIGNS)]);
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the change's card alone: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(String::from_utf8_lossy(&need.words).starts_with("Approve this change's landing as owner?"));
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing lands before the answer");
    d.refuse_sign_off(need, WORDS);
    d.run_until_quiet();
    let runs: usize = d.children(change).into_iter().map(|child| d.runs(child)).sum();
    assert_eq!(runs, 2, "a producer and a repair ran");
    let needs = d.needs();
    let [again] = needs.as_slice() else { panic!("asked again at the repaired head: {needs:?}") };
    assert_ne!(again.words, need.words, "the new card names the repaired head");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing landed on a decline");
    let owner = d.owner();
    d.sign_off(owner, again).expect("the owner signs off again");
    d.run_until("the goal lands", |d| d.task(goal).done);
    assert!(d.task(change).done, "the approved change landed: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
