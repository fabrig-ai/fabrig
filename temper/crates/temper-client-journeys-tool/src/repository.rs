//! Checks of the committed QA setups (tools/repository-step/design.md, 3).

pub use crate::recipe::repository::{
    b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks,
    chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session,
    committed_qa_recipes_never_set_up_the_owned_forge, committed_qa_recipes_read_chain_and_end_on_their_own_checks,
    ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session,
    stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte,
    stock_landing_keeps_turn_landings_configuration_file_for_file,
    stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session,
    tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad,
    tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad,
    turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy,
    widget_commits_the_b0_tree_before_waiting_on_checks,
};
