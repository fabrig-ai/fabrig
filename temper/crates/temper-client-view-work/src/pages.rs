//! Work pages (temper/docs/design/client/view-crates.md, 2.1).
pub mod agent;
pub mod all_home;
pub mod approval;
pub mod ask;
pub mod ask_page;
pub mod change;
pub mod changes;
pub mod chat;
pub mod chat_sheet;
pub mod chats;
pub mod decided;
pub mod document;
pub mod findings;
mod follow_need;
pub mod goal;
pub mod goals;
pub mod home;
pub mod home_cards;
pub mod inbox;
pub(crate) mod milestone;
pub(crate) mod milestones;
pub mod needs;
pub mod new_chat;
mod offers;
pub mod only_you;
pub mod session;
mod stock_need;
pub mod task;
mod task_output;
pub mod tasks;
pub mod tell;
pub mod terminal;
mod tour_focus;
pub mod waits;
pub mod work;
pub use temper_client_view_parts::common::{chat_line, project_name, serves_pages, ways};

fn budgets(me: Option<&jig_client::contract::Me>) -> jig_client::contract::Budgets {
    match me {
        Some(me) => me.budgets,
        None => jig_client::contract::Budgets::Off,
    }
}
