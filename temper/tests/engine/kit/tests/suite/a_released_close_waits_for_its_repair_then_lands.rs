//! A refused close is released once its goal has started a repair: the close waits for the repair to land, asks
//! the check again on the repaired branch, and the goal ends with both changes in main.
//!
//! A port of `goal_closes.rs`'s `a_released_close_waits_until_its_repair_lands`. The port drops the close change's
//! rows (its delegate, the jobs the world holds), the replacement close's inputs and the restart.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_released_close_waits_for_its_repair_then_lands() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.close_refuses(goal, &["test A::rules rule_00"]);
    d.goal_repairs_and_releases(goal, "repair.md", "fixed");
    d.run_until("the goal's repair", |d| d.runs(goal) == 2);
    let [_, closer] = d.children(goal)[..2] else { panic!("the goal's change and its closer") };
    let [close] = d.children(closer)[..] else { panic!("one close under the closer") };
    d.run_until("the close is released", |d| d.task(close).hold.is_none());
    let repair = *d.children(goal).last().expect("the repair's change");
    assert!(!matches!(d.task(repair).phase, PhaseLine::Ended), "the repair is still being made");
    assert_eq!(d.children(closer), [close], "the close waits: no close was asked again");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"repair.md").as_deref(), Some(b"fixed".as_slice()));
}
