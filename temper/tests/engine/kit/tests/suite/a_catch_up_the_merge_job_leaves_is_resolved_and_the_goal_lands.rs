//! A catch-up whose merge job leaves a conflict goes to a resolution run, and the goal lands.
//! A port of `catch_up.rs`'s `a_catch_up_the_merge_job_cannot_settle_goes_to_a_resolution` and `squash_in.rs`'s
//! `a_conflicting_catch_up_resolves_then_lands_merged_on_the_goals_turn` (deleted from the world; the turn's merge
//! parents stay with the world's `a_clean_catch_up_lands_merged_on_the_goals_turn`).
//!
//! The port drops the job's words as the resolution's spec and its checkout's merge start. It keeps what a person sees: main and the goal each add a file, the
//! catch-up is a delegate of the goal, a run of its own resolves what the job left, and the goal ends done
//! with both files in main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, Who, deploy_catching_up};

#[test]
fn a_catch_up_the_merge_job_leaves_is_resolved_and_the_goal_lands() {
    let mut d = deploy_catching_up();
    let (goal, _) = d.goal_held_while_main_moves(
        Ask::words("Add a file").file("goal.md", "the goal"),
        Ask::words("Add main's file").file("main.md", "beside"),
    );
    d.next(Who::Task(goal), Act::Leave);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"goal.md").as_deref(), Some(b"the goal".as_slice()), "the goal's file landed");
    assert_eq!(d.file(b"main", b"main.md").as_deref(), Some(b"beside".as_slice()), "beside main's own");
    let kids = d.children(goal);
    let unwayed: Vec<_> = kids.into_iter().filter(|kid| d.task(*kid).recipe.is_none()).collect();
    let [catch_up, _landing] = unwayed.as_slice() else { panic!("a catch-up and a landing: {unwayed:?}") };
    let parts = d.children(*catch_up);
    let runs: Vec<_> = parts.iter().map(|part| d.runs(*part)).collect();
    assert_eq!(runs.iter().sum::<usize>(), 1, "one run resolved what the job left: {parts:?} ran {runs:?}");
    assert_eq!(runs.first(), Some(&0), "the merge job, the catch-up's first delegate, ran no agent");
    d.close();
}
