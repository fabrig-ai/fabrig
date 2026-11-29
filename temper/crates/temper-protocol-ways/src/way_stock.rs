//! The stock way and defaults texts (temper/docs/design/protocol/way-file.md, 6 and 8).
use crate::way_recipe::chat;
use crate::way_toml::File;
use crate::{Defaults, Recipe, StockWay, read_ways_toml};
use alloc::boxed::Box;

#[expect(clippy::disallowed_macros, reason = "stock and the gallery share the built-in way text")]
pub(crate) const HAND_IT_OVER: &[u8] = include_bytes!("stock/hand-it-over.toml");
#[expect(clippy::disallowed_macros, reason = "stock and the gallery share the built-in way text")]
pub(crate) const MILESTONE: &[u8] = include_bytes!("stock/milestone.toml");

#[expect(clippy::disallowed_macros, reason = "the design supplies Pair as a build-included stock way")]
const PAIR: &[u8] = include_bytes!("stock/pair.toml");

#[expect(clippy::disallowed_macros, reason = "the stock and the gallery share the built-in landing exit text")]
pub const STOCK_LAND: StockWay = StockWay { name: b"land", text: include_bytes!("stock/land.toml") };

#[expect(clippy::disallowed_macros, reason = "the design supplies stock defaults and chat as one built-in TOML text")]
const DEFAULTS: &[u8] = include_bytes!("stock/defaults.toml");

/// The stock ways the engine offers, in order.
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
#[must_use]
pub fn stock_defaults() -> (Defaults, Box<[Recipe]>) {
    let parsed = read_ways_toml(DEFAULTS).expect("the built-in defaults read");
    (parsed.defaults, parsed.tasks)
}

/// Read just the stock recipe so omission handling can use the same recipe reader.
pub(crate) fn stock_chat() -> Recipe {
    let mut file = File::open(DEFAULTS, true).expect("the built-in defaults read");
    let raw = file.value(file.root(), b"chat").expect("the built-in defaults hold a chat recipe");
    let recipe = chat(&mut file, raw);
    assert_eq!(file.faults.count(), 0, "the built-in chat recipe reads");
    recipe
}
