mod census;
mod lists;
mod notes;
mod output;
mod reads;
mod turn;
mod workers;

mod acts;
mod conditions;

mod digest;

mod pending;
mod wait;

mod account_waits;
mod accounts;
mod catalogue_windows;

mod account_acts;

mod chat_files;
mod choices;
mod copy;

mod chat_request;
mod chat_template;

mod amend_choice;

pub(super) mod project_waits;
mod task_waits;
mod task_words;

mod amend_controls;

mod settings;
mod settings_review_groups;

mod task_settings;

pub(super) mod projects;

mod proposal;
mod proposal_rows;
mod replays;

mod specification;

mod goal_template;
mod milestone;
mod party;
mod person_answers;
mod restore;
mod role;
mod start_model;

mod project_delete;
pub(super) mod project_role;
mod visibility;

fn malformed_setting(
    setting: jig_client::contract::Setting,
    fault: jig_client::contract::SettingFault,
) -> jig_client::contract::Malformed {
    jig_client::contract::Malformed::Settings(jig_client::contract::MalformedSettings { setting, fault, detail: None })
}

mod need;

mod mcp_calls;
mod mcp_follow_ups;
pub(super) use mcp_calls::{assert_printed_calls, assert_printed_reads};
