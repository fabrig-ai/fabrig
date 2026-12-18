//! The kit's deployment: what a test may count on before it begins.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy};

mod a_box_persons_change_waits_in_needs_until_their_review_lands_it;
mod a_box_with_no_sign_in_reads_its_handover_once;
mod a_cancelled_held_change_ends;
mod a_cancelled_repair_holds_saying_so_and_released_repairs_again;
mod a_catch_up_the_merge_job_leaves_is_resolved_and_the_goal_lands;
mod a_change_conflicting_with_main_is_merged_by_its_merge_job_and_lands;
mod a_change_is_reviewed_and_lands_in_main;
mod a_change_lands_in_a_github_projects_main;
mod a_change_opened_behind_main_is_updated_before_it_lands;
mod a_change_red_on_ci_is_repaired_and_lands;
mod a_change_story_passes_the_worlds_checks_and_restart_oracle;
mod a_change_waits_while_its_producer_runs_then_stalls_once_it_ends;
mod a_chat_reports;
mod a_clean_updates_red_names_its_failing_check;
mod a_cleared_result_names_its_tier_run;
mod a_conflict_the_merge_job_leaves_is_resolved_and_lands;
mod a_copy_from_an_unknown_source_ends_the_row_in_the_words_the_forge_gave;
mod a_dependency_question_reaches_the_person_and_their_answer_lands_the_change;
mod a_failed_producer_holds_and_reaches_its_persons_needs;
mod a_failed_review_is_asked_again_and_the_third_holds_the_change_naming_it;
mod a_failed_review_repair_holds_naming_its_account_and_a_release_repairs_again;
mod a_fake_forges_seeded_repositories_are_adopted_then_it_connects_and_the_bot_holds_write_on_each;
mod a_first_organization_named_as_the_bot_is_refused_before_any_run;
mod a_first_repository_asked_at_set_up_is_made_with_the_starter_workflow;
mod a_git_token_of_another_user_is_refused_in_the_words_for_that;
mod a_github_app_made_by_its_manifest_connects_and_its_installation_is_accepted_at_the_setup_url;
mod a_github_projects_change_holds_while_its_installation_is_suspended;
mod a_github_repository_on_an_accepted_installation_is_adopted;
mod a_goal_answers_its_changes_question_and_the_change_lands;
mod a_goal_is_told_why_its_change_holds;
mod a_goal_lands_its_changes_in_main;
mod a_goal_makes_two_changes_the_second_after_the_first;
mod a_goal_whose_forge_refuses_for_good_holds_naming_the_fault;
mod a_goal_whose_report_answers_its_request_ends_with_the_answers;
mod a_goals_branch_goes_with_its_landing;
mod a_goals_landing_pull_is_titled_by_its_first_line;
mod a_goals_last_change_lands_and_it_closes_with_no_agent_run;
mod a_handed_branch_lands_in_main;
mod a_held_change_goes_on_when_ci_turns_green;
mod a_home_rule_asks_for_review_on_land;
mod a_home_rule_keeps_a_pull_for_each_goal_change;
mod a_landed_change_waits_for_main_to_clear_it;
mod a_landed_rule_holds_changes_until_an_owner_approves;
mod a_later_approved_change_lands_while_the_earlier_waits;
mod a_later_passing_run_repairs_red;
mod a_live_producer_past_the_stall_delivers_and_lands;
mod a_making_on_a_forge_not_connected_yet_waits_and_is_made_once_it_connects;
mod a_managed_forge_restarted_without_an_admin_record_shows_not_connected;
mod a_milestones_dependent_goal_starts_when_the_first_ends;
mod a_missing_file_at_started_reconciles_the_kept_token_and_names_the_stop;
mod a_name_already_taken_ends_the_row_typed_taken_in_the_persons_words;
mod a_pasted_github_app_connects_as_its_bot_and_lists_its_accepted_installations_repositories;
mod a_persons_change_asks_them_and_their_answer_lands_it;
mod a_persons_request_for_changes_repairs_with_its_remarks;
mod a_persons_words_reach_the_changes_running_producer;
mod a_playground_first_repository_adds_its_main_beside_the_starter_workflow;
mod a_present_handover_is_taken_even_when_an_admin_record_is_kept_and_even_when_it_differs;
mod a_project_way_adds_a_safety_review_unless_only_docs_change;
mod a_question_open_past_the_stall_holds_nothing;
mod a_read_only_app_connects_and_leaves_its_hook_as_github_has_it;
mod a_red_run_blames_the_landing_whose_tests_fail_and_clears_the_others;
mod a_refused_close_holds_naming_its_failures_and_wakes_the_goal_once;
mod a_refused_key_is_told_on_the_forge_and_a_retry_connects;
mod a_released_change_asks_its_review_afresh_and_lands;
mod a_released_change_checks_its_moved_branch_afresh;
mod a_released_close_waits_for_its_repair_then_lands;
mod a_released_failed_producer_makes_a_fresh_one_and_its_requester_hears_it_land;
mod a_removal_that_fails_stops_the_forge_naming_the_errno;
mod a_request_for_changes_is_repaired_and_lands;
mod a_restored_box_takes_a_handover_prepared_after_serving_started;
mod a_restored_box_with_no_new_handover_connects_after_its_second_read;
mod a_revoked_key_stops_the_forge;
mod a_roleless_person_is_given_the_other_persons_user;
mod a_ruling_reaches_the_next_review_and_the_change_lands;
mod a_sample_first_repository_adds_its_hello_and_test_in_order_beside_the_samples_workflow;
mod a_second_making_waits_for_the_first_and_both_are_made;
mod a_silent_runner_past_the_bound_ends_landed_uncleared;
mod a_stalled_change_holds_and_reaches_its_persons_needs;
mod a_stalled_change_in_a_goal_reaches_its_goal;
mod a_suspended_installation_shows_suspended_and_its_repositories_are_not_listed;
mod a_takeover_that_stops_at_started_fails_naming_its_step_and_keeps_the_file;
mod a_token_that_is_not_an_admins_is_refused_and_the_row_names_it;
mod a_welcome_names_the_repository_only_of_the_forges_one_accepted_installation;
mod a_writers_approval_does_not_count;
mod a_writers_link_is_refused;
mod adopting_a_repository_of_another_account_than_the_accepted_installations_is_refused;
mod adopting_a_repository_that_does_not_exist_is_refused_not_found;
mod adopting_an_existing_repository_passes_access_and_the_bot_holds_write_with_one_hook;
mod adopting_on_an_account_without_an_accepted_installation_is_refused;
mod after_a_stopped_takeover_the_box_leaves_an_admins_handover_and_set_up_asked_again_connects;
mod after_the_api_token_is_revoked_replacing_both_tokens_of_the_same_user_reconnects;
mod an_admins_api_token_is_refused_in_the_persons_words_and_the_forge_does_not_connect;
mod an_admins_token_connects_a_managed_forge_as_its_bot;
mod an_admins_token_with_a_first_repository_makes_it_with_the_starter_workflow_and_the_bot_can_write;
mod an_amended_change_is_rebriefed_and_lands_what_the_amendment_asks;
mod an_amended_change_keeps_its_producers_question_open_until_answered;
mod an_answer_that_adds_a_dependency_waits_for_it_to_land;
mod an_approved_change_amended_is_reviewed_again;
mod an_asked_forge_takes_its_handover_at_started_and_connects;
mod an_empty_making_makes_the_repository_with_the_starter_workflow;
mod an_ended_forge_reads_no_handover_and_never_connects;
mod an_escalated_question_reaches_the_goal_and_its_answer_the_producer;
mod an_existing_unmarked_bot_login_is_refused_and_the_row_names_it;
mod an_inapplicable_change_ends_done_without_a_hold;
mod an_installation_reaching_many_repositories_lists_them_page_after_page;
mod an_outdated_close_catches_up_from_main_and_closes_again;
mod an_outside_push_to_a_goals_branch_holds_its_landing_naming_the_move;
mod an_owned_box_forge_with_its_handover_file_takes_over_reconciles_and_connects_as_its_bot;
mod an_owner_links_their_forgejo_account_and_their_approval_of_a_change_then_counts;
mod an_uninstalled_installation_marks_its_adopted_repository;
mod an_unknown_or_spent_code_is_refused;
mod an_unreadable_handover_file_stops_the_forge_naming_the_file;
mod another_apps_key_is_refused_and_the_connection_stays;
mod copying_a_public_repository_on_a_connected_managed_forge_makes_it;
mod direct_funding;
mod duplicate_approvals_count_once;
mod installing_again_after_an_abandoned_tab_offers_a_fresh_state_and_the_setup_url_goes_back;
mod landed_work_supersedes_a_held_close;
mod linking_again_replaces_the_link;
mod main_moving_under_a_goal_is_caught_up_and_the_goal_lands_both;
mod past_its_question_bound_a_change_holds_until_its_goal_releases_it;
mod pasted_tokens_of_one_plain_user_connect_the_forge_as_that_user;
mod queued_ci_past_the_runner_wait_holds_naming_the_runners;
mod replacing_the_git_token_alone_reconnects_the_forge_as_the_same_user;
mod replacing_the_key_of_a_connected_app_reconnects_it_with_its_installations;
mod replacing_with_another_users_tokens_is_refused_naming_the_forges_bot;
mod restarted_with_its_records_and_no_file_an_owned_forge_reconciles_and_connects_as_the_same_bot;
mod stock_land_lands_after_ci_without_a_review;
mod the_change_lands_nothing_while_its_question_is_up;
mod words_after_the_producer_ends_are_refused;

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
