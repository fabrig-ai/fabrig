//! Codec worlds (temper/docs/design/testing/tiers.md, 1).

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

#[path = "../support/store.rs"]
mod fixture;
#[path = "../support/protection.rs"]
mod protection;

mod client_wire;
mod records;
mod store_cards;
mod store_protection;
mod store_queue;
mod stored_layouts;
mod values;
mod worker_wire;

mod fuzzy {
    mod client_wire;
    mod public_wire;
    mod records;
    mod store;
    mod worker_wire;
}

mod largest_memory;
