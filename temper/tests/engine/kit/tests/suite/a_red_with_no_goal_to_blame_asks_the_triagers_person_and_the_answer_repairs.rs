//! A red no goal owns has no culprit to ask, so the triager asks its own person; their answer lets it repair.
//! A port of `red_findings/escalations.rs`'s `mixed_or_unreachable_culprits_ask_the_triagers_person`.
//!
//! The port drops the two findings blamed on two persons and on one the project cannot reach, which the
//! step tests of `temper-engine-domain-forge` keep, and the question's single use, which the world's
//! `the_repair_choice_is_single_use_and_its_goal_takes_no_ordinary_slot` keeps. It keeps the story a person
//! sees: the question is a card in Needs you, and their answer has the repair made, landed and the red cleared.
use temper_engine_kit::{Act, FAILING, NeedKind, PASSING, Who, deploy_triaged};

#[test]
fn a_red_with_no_goal_to_blame_asks_the_triagers_person_and_the_answer_repairs() {
    let mut d = deploy_triaged();
    d.next(
        Who::Charter("triager"),
        Act::Escalate {
            findings: &["1"],
            question: "Two tests broke in main. Repair them?",
            choices: &["A repair goal", "Backlog them"],
        },
    );
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one card in Needs you: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    assert!(
        need.words.starts_with(b"Two tests broke in main. Repair them?"),
        "{:?}",
        String::from_utf8_lossy(&need.words)
    );
    assert!(d.pulls().is_empty(), "nothing is repaired before the person answers");
    d.next(Who::Charter("triager"), Act::RepairAnswered(&["1"]));
    d.answer(need, "A repair goal");
    d.run_until_quiet();
    d.play_tier_runs();
    assert!(d.needs().is_empty(), "the card is answered");
    assert_eq!(d.file(b"main", b"failures").as_deref(), Some(PASSING.as_bytes()), "the repair is in main");
    assert!(d.findings().is_empty(), "the passing run cleared the finding");
}
