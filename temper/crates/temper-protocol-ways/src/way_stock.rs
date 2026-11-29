//! The stock way and defaults texts (temper/docs/design/protocol/way-file.md, 6 and 8).
use crate::{Defaults, Recipe, StockWay, read_ways_toml};
use alloc::boxed::Box;

/// The stock ways, in offer order.
#[expect(clippy::disallowed_macros, reason = "the design supplies stock ways as build-included TOML texts")]
#[must_use]
pub fn stock_ways() -> &'static [StockWay] {
    const WAYS: &[StockWay] = &[
        StockWay { name: b"hand-it-over", text: include_bytes!("stock/hand-it-over.toml") },
        StockWay { name: b"milestone", text: include_bytes!("stock/milestone.toml") },
        StockWay { name: b"pair", text: include_bytes!("stock/pair.toml") },
    ];
    WAYS
}

/// The stock defaults and their gate recipes, separate from a project's written values.
#[expect(clippy::disallowed_macros, reason = "the design supplies stock ways as build-included TOML texts")]
#[must_use]
pub fn stock_defaults() -> (Defaults, Box<[Recipe]>) {
    let parsed = read_ways_toml(include_bytes!("stock/defaults.toml")).expect("the built-in defaults read");
    (parsed.defaults, parsed.tasks)
}
