//! Draw the playground's answer mode and its cut before a late arrival receipt.
use crate::playground::{
    end,
    history::{small_history, started},
    row, start,
};
use skein_lib::Duration;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

#[test]
fn playground_cuts_retire_the_history_receipt_in_either_answer_mode() {
    for seed in 0..8 {
        let mut rng = skein_lib::Rng::new(seed);
        let early = rng.below(2) == 0;
        let reset = rng.below(2) == 0;
        let (mut d, sign_in) = small_history(!early, true, Box::new([]));
        start(&mut d, sign_in);
        let attempt = d.root.forge().playground_request().expect("live attempt");
        if reset {
            end(&mut d, sign_in);
        } else {
            d.fire_at(Duration::from_secs(10));
            d.settle();
        }
        d.root.test_playground_arrived(attempt);
        d.send(engine::Event::Forge(Box::new(forge::Event::Settle)));
        d.settle();
        let expected = match (early, reset) {
            (true, _) => forge::StartAnswer::Running,
            (false, true) => forge::StartAnswer::NotOffered,
            (false, false) => forge::StartAnswer::Failed(forge::StartFailure::History),
        };
        assert_eq!(started(&d, 81), [&expected]);
        assert!(d.root.forge().playground_request().is_none());
        assert_eq!(row(&d).is_none(), reset);
        if !reset {
            end(&mut d, sign_in);
        }
    }
}
