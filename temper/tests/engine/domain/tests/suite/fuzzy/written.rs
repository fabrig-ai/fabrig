//! A proposed ways order cannot select the way that writes it (temper/docs/design/domain/forge/change/written.md, 4).
use crate::forge_routes::written::{assert_save_order, competing_saves};
use skein_lib::Rng;
use skein_world::sweep::cases;
use std::convert::Infallible;

const SEEDS: u64 = 8;

#[test]
fn saved_ways_use_the_held_catalogue() {
    cases(skein_world::this_test!("saved_ways_use_the_held_catalogue"), 0..SEEDS, |seed| {
        let mut draws = Rng::new(seed);
        let held = draws.below(2) == 0;
        let proposed = draws.below(2) == 0;
        let key = 100 + u8::try_from(draws.below(40)).expect("key range");
        assert_save_order(held, proposed, key, false);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn competing_standalone_saves_retry_only_a_definite_collision() {
    cases(skein_world::this_test!("competing_standalone_saves_retry_only_a_definite_collision"), 0..SEEDS, |seed| {
        let mut draws = Rng::new(seed);
        let same_head = draws.below(2) == 0;
        let key = 115 + u8::try_from(draws.below(20)).expect("key range");
        competing_saves(same_head, key, draws.below(13));
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
