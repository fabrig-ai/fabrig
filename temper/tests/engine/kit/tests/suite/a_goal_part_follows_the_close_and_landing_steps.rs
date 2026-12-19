//! A goal's part on a page says it is closing while its close check runs and landing once the close has ended, and
//! says neither before its work lands.
//!
//! A port of `close_change.rs`'s `a_goal_part_watch_follows_the_close_and_landing_steps`. The port drops the watch's
//! redeliveries (the watch redelivers a goal's line when its figure changes: the engine's step tests hold that, in
//! `goal_closing_follows_the_live_closer_and_marks_only_figure_changes`), the hand-made change and the closer's rows.
use temper_engine_kit::{Ask, Closing, GOAL, deploy_closing};

#[test]
fn a_goal_part_follows_the_close_and_landing_steps() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    assert_eq!(d.goal_closing(goal), Closing::Not, "before its work lands");
    d.run_until("the close check runs", |d| d.goal_closing(goal) == Closing::Checking);
    d.run_until("the landing", |d| d.goal_closing(goal) == Closing::Landing);
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended done");
}
