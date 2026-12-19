//! A project that keeps a plan directory of its own in main: a goal's file in that directory lands like any other,
//! and nothing of the goal's own plan is kept from it.
//!
//! A port of `goal_plan_close.rs`'s `a_project_plan_lands_as_content_without_plan_reads`. The port reads main and
//! the goal's record; the world's reads of the plan's files, and the landing's rows, are the units' of the closer.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_projects_own_plan_directory_takes_a_goals_files_as_content() {
    let mut d = deploy_closing();
    d.push(b"main", ".goal/project.md", "shared plan");
    let goal = d.work(&GOAL, Ask::words("Build the feature").file(".goal/plan.md", "the goal's file"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {view:?}");
    assert_eq!(d.file(b"main", b".goal/plan.md").as_deref(), Some(b"the goal's file".as_slice()), "it landed");
    assert_eq!(d.file(b"main", b".goal/project.md").as_deref(), Some(b"shared plan".as_slice()), "main's stays");
    assert_eq!(d.plan(goal), [], "no plan of the goal's own is kept");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("The landing: pull request #"), "{result}");
}
