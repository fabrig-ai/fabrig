//! Joint workers channel on the simulated kernel (protocol/channel/testing.md, 1).
pub mod fixtures;
pub mod job_output;
mod processes;
pub mod referee;
mod relay;
pub mod restarts;
pub mod stories;
pub mod world;

mod account_setup;
mod drive;
mod failed_starts;
mod live_input;
mod live_text;
pub mod program_sources;

pub mod both_ways;
pub mod program_runs;

pub mod worker_orders;

pub mod list_read;

pub mod usage_read;

#[cfg(test)]
#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

#[cfg(test)]
mod cursor_fixture;
