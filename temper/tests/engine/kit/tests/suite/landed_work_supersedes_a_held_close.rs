//! A refused close is held; before anyone releases it, the goal's new work lands in its branch: the held close is
//! superseded and cancelled, a new close is asked, and the goal ends without naming the superseded one.
//!
//! A port of `goal_closes.rs`'s `landed_work_supersedes_an_unreleased_held_close`. The port drops the replacement
//! close's request words and the closer's close list; `a_superseded_close_does_not_count_against_the_bound` stays
//! with the world's tests.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn landed_work_supersedes_a_held_close() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.close_refuses(goal, &["test A::rules rule_00"]);
    d.goal_repairs(goal, "repair.md", "fixed", false);
    d.run_until("the goal's repair", |d| d.runs(goal) == 2);
    let [_, closer] = d.children(goal)[..2] else { panic!("the goal's change and its closer") };
    let [close] = d.children(closer)[..] else { panic!("one close under the closer") };
    d.run_until_quiet();
    let superseded = d.task(close);
    assert!(matches!(superseded.phase, PhaseLine::Ended) && !superseded.done, "the held close ended: {superseded:?}");
    let why = String::from_utf8_lossy(&superseded.result.expect("its ending words")).into_owned();
    assert!(why.starts_with("superseded by the goal's new work: changes "), "{why}");
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"repair.md").as_deref(), Some(b"fixed".as_slice()));
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(!result.contains(&format!("- T{close} ")), "{result}");
}
