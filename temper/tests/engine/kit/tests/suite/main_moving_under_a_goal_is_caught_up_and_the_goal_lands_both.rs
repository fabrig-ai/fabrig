//! Main moves under a goal's held branch: the goal is caught up with no agent and lands its file beside main's.
//! A port of `catch_up.rs`'s `a_catch_up_merges_mains_commit_into_a_branch_at_the_goal_branchs_tip` and
//! `catch_ups.rs`'s `landing_makes_a_catch_up_that_merges_into_the_held_branch`.
//!
//! The port drops the catch-up's task words, its job's checkout, base and merge parents, and the held branch's
//! `caught_up` record. It keeps what a person sees: a change lands in main while
//! the goal holds its branch, the goal's page shows a catch-up delegate that no agent ran, and the goal ends
//! done with both files in main. The owner's push to main does not catch a goal up: only a landing does, and
//! only where the goal's way asks for it (`deploy_catching_up`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, deploy_catching_up};

#[test]
fn main_moving_under_a_goal_is_caught_up_and_the_goal_lands_both() {
    let mut d = deploy_catching_up();
    let (goal, _) = d.goal_held_while_main_moves(
        Ask::words("Add a file").file("goal.md", "the goal"),
        Ask::words("Add main's file").file("main.md", "beside"),
    );
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"goal.md").as_deref(), Some(b"the goal".as_slice()), "the goal's file landed");
    assert_eq!(d.file(b"main", b"main.md").as_deref(), Some(b"beside".as_slice()), "beside main's own");
    // Of no way: the goal's landing in main and the catch-up that came before it.
    let kids = d.children(goal);
    let unwayed: Vec<_> = kids.into_iter().filter(|kid| d.task(*kid).recipe.is_none()).collect();
    let [catch_up, landing] = unwayed.as_slice() else { panic!("a catch-up and a landing: {unwayed:?}") };
    assert!(d.task(*catch_up).done && d.task(*landing).done, "both ended done");
    assert_eq!(d.runs(*catch_up), 0, "no agent caught the goal up");
    d.close();
}
