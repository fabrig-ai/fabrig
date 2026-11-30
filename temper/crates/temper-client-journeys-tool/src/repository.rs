//! Checks of the committed journeys and QA setups (tools/repository-step/design.md, 3).

pub use crate::recipe::repository::{
    b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks,
    chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session,
    committed_qa_recipes_never_set_up_the_owned_forge, committed_qa_recipes_read_chain_and_end_on_their_own_checks,
    ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session,
    stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte,
    stock_landing_keeps_turn_landings_configuration_file_for_file,
    stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session,
    tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad,
    turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy,
    widget_commits_the_b0_tree_before_waiting_on_checks,
};
use std::{fs, path::Path};
use temper_client_walk_lines::layout::{TUI, WEB};

pub fn the_overlay_is_empty(root: &Path) {
    let overlay = fs::read(root.join(WEB).join("overlay.css")).expect("committed overlay.css");
    assert!(
        overlay.is_empty(),
        "overlay.css holds a request: move its rules into temper.css or task-pages.css, and empty it"
    );
}
pub fn every_journey_has_its_description(root: &Path) {
    descriptions(&root.join(WEB)).expect("committed journey descriptions");
}
pub fn the_tui_overlay_is_empty(root: &Path) {
    let overlay = fs::read(root.join(TUI).join("overlay.css")).expect("committed TUI overlay.css");
    assert!(overlay.is_empty(), "TUI overlay.css holds a request; move its rules into the theme and empty it");
}

pub fn every_tui_journey_has_its_description(root: &Path) {
    descriptions(&root.join(TUI)).expect("committed TUI journey descriptions");
}

pub(crate) fn descriptions(root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|why| why.to_string())? {
        let entry = entry.map_err(|why| why.to_string())?;
        let path = entry.path();
        if entry.file_type().map_err(|why| why.to_string())?.is_dir()
            && path.join("walk").is_file()
            && !fs::read_to_string(path.join("README.md")).is_ok_and(|text| !text.trim().is_empty())
        {
            return Err(format!("{} needs a README.md holding its description", path.display()));
        }
    }
    Ok(())
}
