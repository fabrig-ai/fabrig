//! Checks of the committed QA setups (tools/repository-step/design.md, 3).

use skein_scratch::paths::workspace;
use temper_client_journeys_tool::repository;
use temper_recordings::{b0, b1};

#[test]
fn committed_qa_recipes_read_chain_and_end_on_their_own_checks() {
    repository::committed_qa_recipes_read_chain_and_end_on_their_own_checks(&workspace());
}

#[test]
fn stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte() {
    repository::stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte(&workspace());
}

#[test]
fn stock_landing_keeps_turn_landings_configuration_file_for_file() {
    repository::stock_landing_keeps_turn_landings_configuration_file_for_file(&workspace());
}

#[test]
fn stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session() {
    repository::stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session(&workspace());
}

#[test]
fn turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy() {
    repository::turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy(&workspace());
}

#[test]
fn ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session() {
    repository::ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(&workspace());
}

#[test]
fn chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session() {
    repository::chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(&workspace());
}

#[test]
fn committed_qa_recipes_never_set_up_the_owned_forge() {
    repository::committed_qa_recipes_never_set_up_the_owned_forge(&workspace());
}

#[test]
fn widget_commits_the_b0_tree_before_waiting_on_checks() {
    repository::widget_commits_the_b0_tree_before_waiting_on_checks(&workspace(), b0::FORGE);
}

#[test]
fn b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks() {
    repository::b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks(&workspace(), b1::FORGE);
}

#[test]
fn tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad() {
    repository::tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad(&workspace());
}

#[test]
fn tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad() {
    repository::tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad(&workspace());
}
