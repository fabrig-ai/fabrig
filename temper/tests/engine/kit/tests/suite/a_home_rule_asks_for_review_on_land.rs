//! A home landing rule that asks for a review makes a handed branch wait for it: CI alone does not land it.
//! A port of `landing_file.rs`'s `a_home_rule_asks_for_review_on_land`.
//!
//! The port drops the change row's gate and the delegate's head. It keeps what a person sees: with the rule the
//! change has one reviewer, and while the reviewer is unanswered nothing lands; once it approves the file is in
//! main.
use temper_engine_kit::{Act, Ask, LAND, Who, deploy};

const EVERY_LANDING_REVIEW: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch"], last = "open", value = "" }
enforce = true
ci = true
up_to_date = true
gates = [{ number = 1, blocking = true, freshness = "clean" }]
"#;

#[test]
fn a_home_rule_asks_for_review_on_land() {
    let ask = || Ask::words("Land the docs").branch("docs/handed").file("docs/example.md", "Handed");
    let mut waiting = deploy();
    waiting.add_way(&[(b".temper/landing.toml", EVERY_LANDING_REVIEW)]);
    let task = waiting.work(&LAND, ask());
    waiting.next(Who::Task(task), Act::Wait);
    waiting.run_until_quiet();
    assert_eq!(waiting.children(task).len(), 1, "the rule asks one review");
    assert!(!waiting.task(task).done, "CI alone cannot land under this rule");
    assert_eq!(waiting.file(b"main", b"docs/example.md"), None);
    assert!(waiting.pulls().iter().all(|pull| pull.merged.is_none()), "no pull merged");

    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", EVERY_LANDING_REVIEW)]);
    let task = d.work(&LAND, ask());
    d.run_until_quiet();
    assert!(d.task(task).done, "the approved change landed");
    assert_eq!(d.file(b"main", b"docs/example.md").as_deref(), Some(b"Handed".as_slice()));
    assert_eq!(d.children(task).len(), 1, "the review was asked");
}
