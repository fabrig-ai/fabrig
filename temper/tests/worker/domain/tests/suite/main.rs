//! Worker domain worlds (temper/docs/design/testing/tiers.md, 1).

#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod chat;
mod close;
mod documents;
mod faults;
mod head;
mod inspection;
mod jobs;
mod land;
mod merge;
mod offers;
mod orders;
mod output;
mod prepare;
mod restarts;
mod runtime;
mod runtime_memory;
mod trial;
mod warm;
mod whole;
mod workload;
mod write;

mod fuzzy {
    mod restarts;
    mod runtime;
    mod whole;
    mod workload;
    mod write;
}
