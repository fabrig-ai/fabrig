#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod activity;
mod added;
mod cadence;
mod circles;
mod close_project;
mod closer;
mod decision_holdings;
mod exceeded;
mod forced;
mod funding;
mod gatherings;
mod holdings;
mod holds;
mod inbox;
mod jobs;
mod kept;
mod kept_start;
mod lifecycle;
mod llm;
mod memory;
mod met;
mod open;
mod pace;
mod passed;
mod person;
mod placed;
mod procedures;
mod proposals;
mod questions;
mod recurring;
mod referee;
mod repin_order;
mod replay;
mod restart;
mod restore_open;
mod standing;
mod standing_lifecycle;
mod standing_renewal;
mod started_from;
mod verdict_fields;
mod words;

mod fuzzy {
    mod amendments;
    mod attempt_sources;
    mod lifecycle;
    mod passed;
    mod recipes;
    mod standing;
}
