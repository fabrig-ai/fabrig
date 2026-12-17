//! Codec worlds (temper/docs/design/testing/tiers.md, 1).

#[path = "../support/store.rs"]
mod fixture;
#[path = "../support/protection.rs"]
mod protection;

mod client_wire;
mod records;
mod store_cards;
mod store_protection;
mod store_queue;
mod values;
mod worker_wire;

mod fuzzy {
    mod client_wire;
    mod public_wire;
    mod records;
    mod store;
    mod worker_wire;
}
