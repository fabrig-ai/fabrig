//! A home rule that wants a pull for the goal's branch keeps one for each of the goal's changes.
//! A port of `stock_goal.rs`'s `a_home_rule_keeps_a_pull_for_each_goal_change`.
//!
//! The port drops the member pulls' heads, bases and the writes' count, the goal branch's tip, and the stock's
//! queue and turn worlds. It keeps what the owner sees: with the rule in the home's `.temper/landing.toml`, each
//! change has its own merged pull, and the goal still lands both files in main.
use temper_engine_kit::{Ask, GOAL, deploy};

const GOAL_PULLS: &str = r#"[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = true
"#;

#[test]
fn a_home_rule_keeps_a_pull_for_each_goal_change() {
    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", GOAL_PULLS.as_bytes())]);
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
    let pulls = d.pulls();
    assert_eq!(pulls.len(), 3, "a pull for each change and one for the goal: {pulls:?}");
    assert!(pulls.iter().all(|pull| pull.merged.is_some()), "every pull merged: {pulls:?}");
    assert_eq!(pulls.iter().filter(|pull| pull.base.as_ref() == b"main").count(), 1, "one pull into main");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"two".as_slice()));
}
