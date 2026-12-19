//! A goal whose second change the person cancels closes and lands what the first made: its report names the
//! change that ended without landing and the landing, and main holds the first change's file alone.
//!
//! A port of `goal_closer.rs`'s `a_closer_closes_lands_and_reports`. The port drops the close request, the landing's
//! row and what it holds, the goal's hold of its branch, and the changes that landed in the report: a change a goal
//! lands into its branch without a pull is not listed, as the kit's goal makes them. The report's words stay with
//! the closer's unit tests.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_goals_report_names_the_change_that_ended_without_landing_and_the_landing() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.run_until("both changes", |d| d.children(goal).len() >= 2);
    let [_, second, ..] = d.children(goal)[..] else { panic!("the goal's changes") };
    d.cancel(second);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "the first change landed");
    assert_eq!(d.file(b"main", b"second.md"), None, "the cancelled one did not");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains(&format!("Ended without landing:\n- T{second} ")), "{result}");
    assert!(result.contains(": cancelled"), "{result}");
    assert!(result.contains("The landing: pull request #"), "{result}");
}
