//! The stock way and defaults texts (temper/docs/design/protocol/way-file.md, 6 and 8).
use crate::{Defaults, Recipe, StockWay, read_ways_toml};
use alloc::boxed::Box;

#[expect(clippy::disallowed_macros, reason = "stock and the gallery share the built-in way text")]
pub(crate) const HAND_IT_OVER: &[u8] = include_bytes!("stock/hand-it-over.toml");
#[expect(clippy::disallowed_macros, reason = "stock and the gallery share the built-in way text")]
pub(crate) const MILESTONE: &[u8] = include_bytes!("stock/milestone.toml");

#[expect(clippy::disallowed_macros, reason = "the design supplies Pair as a build-included stock way")]
const PAIR: &[u8] = include_bytes!("stock/pair.toml");

/// The stock ways, in offer order.
#[must_use]
pub fn stock_ways() -> &'static [StockWay] {
    const WAYS: &[StockWay] = &[
        StockWay { name: b"hand-it-over", text: HAND_IT_OVER },
        StockWay { name: b"milestone", text: MILESTONE },
        StockWay { name: b"pair", text: PAIR },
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
