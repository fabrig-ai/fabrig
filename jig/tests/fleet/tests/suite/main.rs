#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod host_kinds;
mod jobs;
mod memory;
mod models;
mod notices;
mod output;
mod ownership_capacity;
mod program_sources;
mod reads;
mod referee;
mod restart;
mod simulation;
mod turns;

mod fuzzy {
    mod simulation;
    mod turns;
}
