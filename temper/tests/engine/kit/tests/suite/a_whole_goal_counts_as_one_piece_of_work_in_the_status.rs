//! A goal's change lands on its goal branch and the goal then lands once in main: the status counts the goal as one
//! piece in main, beside the change that landed on its branch.
//! A port of `status.rs`'s `a_whole_goal_counts_as_one_piece_of_work_and_only_its_main_landing_reaches_the_brief`.
//!
//! The port drops the run's words (the goal's title is shown, the change's is not): the procedure's words are
//! decided by the step crates' tests, and a person sees the document's counts and brief.
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_whole_goal_counts_as_one_piece_of_work_in_the_status() {
    let mut d = deploy();
    let owner = d.owner();
    d.enable_status_agent(owner).expect("the owner turns the agent on");
    d.look();
    d.work(&GOAL, Ask::words("Add the widget").file("goal.txt", "widget"));
    d.next_sitting();
    let status = d.status(owner);
    assert!(status.written.is_some(), "the next sitting writes the brief");
    assert_eq!((status.landed, status.main), (2, 1), "the change on the goal branch and the goal in main");
    assert_eq!(status.brief_main, Some(1), "only the goal's landing in main reaches the brief");
}
