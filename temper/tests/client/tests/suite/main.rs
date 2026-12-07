mod account_reads;
mod account_tools;
mod accounts;
mod accounts_page;
mod adoption;
mod agent;
mod agent_recovery;
mod agent_turn;
mod amend_tools;
mod asking_chat;
mod b2;
mod builders;
mod call_line;
mod change_panel;
mod chat;
mod chat_accept;
mod chat_draft;
mod chat_files;
mod choice;
mod clearing;
mod composer;
mod connect_forge;
mod connect_model;
mod dashboard;
mod delete_project;
mod dial;
mod dismissed;
mod finding_acceptance;
mod follows;
mod forges;
mod goal_start;
mod goal_start_flags;
mod hold_commands;
mod inbox;
mod inbox_observation;
mod kept_message;
mod limits;
mod milestone_tools;
mod only_you;
mod open_chat;
mod paging;
mod playground;
mod project_delete;
mod project_fund;
mod project_visibility;
mod push;
mod quiet_chat;
mod reading;
mod recovery;
mod remembered_page;
mod settings;
mod settings_tools;
mod status;
mod stories;
mod task;
mod task_tree;
mod tasks_census;
mod tasks_thinking;
mod team;
mod terminal;
mod terminal_approval;
mod to_begin;
mod tui;
mod watch_room;
mod welcome;
mod work;
mod fuzzy {
    mod client;
    mod density;
    mod how;
    mod public_address;
    mod rail_and_work;
    mod tasks;
    mod team;
    mod tell;
}

mod accounts_edges;
mod change_page;
mod change_panel_edges;
mod connect_model_edges;
mod first_repository;
mod first_run_hooks;
mod forge_replace;
mod forgejo_tokens;
mod forges_edges;
mod github_connect;
mod live_text;
mod model;
mod model_check;
mod models;
mod question;
mod second_sign_in;
mod sign_in;
mod sign_in_paste;
mod task_pages;
mod welcome_edges;
mod welcome_m3;
mod welcome_m3_owned;
mod welcome_m4;

mod reloads;

mod person_task_tools;
mod service_party;

mod ways;

fn need_link(question: &[u8]) -> skein_fake_person::Find {
    use skein_fake_person::{Find, Target};
    use skein_ui::Role;
    Find::named(Role::Link, question)
        .within(Box::new([Target::Role { role: Role::Region, name: "Needs you · ".as_bytes().into() }]))
}
