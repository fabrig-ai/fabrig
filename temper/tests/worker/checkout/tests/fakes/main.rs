//! Checkout stories on the fake forge and fake disk (temper/docs/design/domain/worker/README.md, 9).

#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod base_copies;
mod bases;
mod chat;
mod copies;
mod delivery;
mod documents;
mod facts;
mod faults;
mod git;
mod inspection;
mod machine;
mod memory;
mod merges;
mod retries;
mod simulation;
mod stores;
mod workspaces;

mod fuzzy {
    mod chat;
    mod delivery;
    mod documents;
    mod faults;
    mod merges;
    mod simulation;
}
