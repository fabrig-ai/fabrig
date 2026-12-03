//! Tests staged for the work (temper/docs/design/client/view-crates.md, 4.3).
mod all_home;
mod change;
mod changes;
mod chat;
mod chat_line;
mod chats;
mod findings;
pub(crate) mod fixtures;
mod goal;
mod goals;
mod home_cards;
mod limits;
mod milestone;
mod milestones;
mod needs;
mod playground;
mod rail;
mod start_goal;
mod task;
mod tell;
mod watch_refusals;
mod words;
mod work;

pub use fixtures::documents;
use fixtures::{cards, inbox};
