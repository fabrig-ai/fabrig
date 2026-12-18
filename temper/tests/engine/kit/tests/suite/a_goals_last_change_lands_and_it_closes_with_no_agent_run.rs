//! A goal whose last change landed is closed by its close command, with no agent run: its work is in main and
//! it ends done.
//!
//! A port of `goal_closes.rs`'s `a_goal_whose_last_change_lands_closes_with_no_agent_run`. The port drops the
//! closer's and the landing's rows, the count of close changes and the restart oracle's inspection of them.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_goals_last_change_lands_and_it_closes_with_no_agent_run() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"two".as_slice()));
    assert_eq!(d.runs(goal), 1, "the goal's first run began the work; closing took none");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("The landing: pull request #"), "{result}");
}
