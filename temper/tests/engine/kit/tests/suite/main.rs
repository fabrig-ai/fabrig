//! The kit's deployment: what a test may count on before it begins.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy};

mod a_change_is_reviewed_and_lands_in_main;
mod a_change_lands_in_a_github_projects_main;
mod a_change_red_on_ci_is_repaired_and_lands;
mod a_change_story_passes_the_worlds_checks_and_restart_oracle;
mod a_chat_reports;
mod a_dependency_question_reaches_the_person_and_their_answer_lands_the_change;
mod a_github_projects_change_holds_while_its_installation_is_suspended;
mod a_github_repository_on_an_accepted_installation_is_adopted;
mod a_goal_answers_its_changes_question_and_the_change_lands;
mod a_goal_lands_its_changes_in_main;
mod a_handed_branch_lands_in_main;
mod a_milestones_dependent_goal_starts_when_the_first_ends;
mod a_pasted_github_app_connects_as_its_bot_and_lists_its_accepted_installations_repositories;
mod a_project_way_adds_a_safety_review_unless_only_docs_change;
mod a_stalled_change_holds_and_reaches_its_persons_needs;
mod a_suspended_installation_shows_suspended_and_its_repositories_are_not_listed;
mod adopting_on_an_account_without_an_accepted_installation_is_refused;
mod an_uninstalled_installation_marks_its_adopted_repository;
mod direct_funding;
mod past_its_question_bound_a_change_holds_until_its_goal_releases_it;

#[test]
fn a_deployment_is_ready() {
    let mut d = deploy();
    assert!(d.world().signed_in.is_some(), "the owner is signed in");
    assert!(d.world().root.project_temper_revision(1).is_some(), "the project's temper revision is read");
    assert!(d.tip(b"main").is_some(), "the home repository has a main");
}

#[test]
fn deployments_are_independent() {
    let mut first = deploy();
    let tip = first.tip(b"main").expect("ready tip");
    {
        let world = first.world();
        skein_fake_forge_domain::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            b"main",
            b"docs.md",
            b"words",
            1,
        )
        .expect("the owner advances main");
    }
    assert_ne!(first.tip(b"main"), Some(tip), "the first deployment's main moved");
    let second = deploy();
    assert_eq!(second.tip(b"main"), Some(tip), "the second deployment still has the ready tip");
}

#[test]
fn a_task_reads_as_the_page_shows_it() {
    let mut d = deploy();
    let task = d.work(&GOAL, Ask::words("Fix a typo in the docs"));
    let view = d.task(task);
    assert!(!matches!(view.phase, PhaseLine::Ended), "the task is live: {:?}", view.phase);
    assert_eq!(view.result, None);
    assert_eq!(view.hold, None);
    d.run_until_quiet();
    assert!(d.task(task).done, "the goal ran to its end");
}
