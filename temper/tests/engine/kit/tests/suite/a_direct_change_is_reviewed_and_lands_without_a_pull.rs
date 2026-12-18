//! A goal's change is reviewed at its pushed head and lands in the goal's branch with no pull of its own, whether
//! the review passes at once or asks for changes first.
//! A port of `direct_change.rs`'s `a_direct_review_runs_at_the_pushed_head_before_its_turn` and
//! `a_direct_change_under_the_turn_is_ready_without_a_pull`, and of `direct_gates.rs`'s
//! `a_direct_review_passes_or_repairs_at_its_named_head`.
//!
//! The port drops the change row's state and pinned head, the review's opening words naming the base and head,
//! the gate's verdict on the change's panel and the forge's pull traffic. It keeps what a person sees: with a home
//! rule that asks a review and no pull, the change's page says it landed squashed into the goal's branch and
//! names its review, the only pull is the goal's into main, and the file is in main once the goal lands. A review
//! that asks for changes makes a repair that carries its words, and the repaired head is reviewed again.
use temper_engine_kit::{Act, Ask, D, GOAL, Who, deploy};

const REVIEWED: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = false
gates = [{ number = 1, blocking = true, freshness = "clean" }]
"#;

/// A goal with a reviewed home rule and one file, run until its change ends; returns the change's page words.
fn landed(d: &mut D) -> (u64, String) {
    d.add_way(&[(b".temper/landing.toml", REVIEWED)]);
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    d.run_until("the goal ends", |d| d.task(goal).done);
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("the goal's pull alone: {pulls:?}") };
    assert_eq!(pull.base.as_ref(), b"main", "the only pull is the goal's");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "the file is in main");
    (change, String::from_utf8_lossy(&view.result.expect("a result")).into_owned())
}

#[test]
fn a_direct_change_is_reviewed_and_lands_without_a_pull() {
    let mut d = deploy();
    let (_, words) = landed(&mut d);
    assert!(words.contains("Landed: squashed into temper/"), "{words}");
    assert!(words.contains("reviews: approved at"), "the review is named: {words}");
    assert!(!words.contains("pull request"), "{words}");
}

#[test]
fn a_direct_review_that_asks_for_changes_is_repaired_and_lands() {
    let mut d = deploy();
    d.next(Who::Charter("reviewer"), Act::Verdict { pass: false, words: "Cover the edge of the added file." });
    let (_, words) = landed(&mut d);
    assert!(words.contains("repairs: 1: review asked for changes"), "{words}");
    assert!(words.contains("changes requested at"), "the first head was refused: {words}");
    assert!(words.contains("; approved at"), "the repaired head is approved: {words}");
}
