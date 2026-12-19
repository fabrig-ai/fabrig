//! A landing while its person is away makes no look; their return past the sitting shows it as landed since,
//! and the sitting after counts it as seen.
//! A port of `status.rs`'s `coming_back_after_a_landing_says_what_landed`.
//!
//! The port drops the landing queue's tile before the landing and the main-moved line after it: they are drawn
//! from the document by `temper-client-view`'s home tests.
use temper_engine_kit::{Ask, CHANGE, Duration, deploy};

#[test]
fn a_landing_while_away_is_counted_at_the_return_look() {
    let mut d = deploy();
    let owner = d.owner();
    d.look();
    let first = d.status(owner);
    assert_eq!((first.landed, first.seen), (0, 0));
    d.work(&CHANGE, Ask::words("Small fix"));
    assert_eq!(d.status(owner), first, "landing while away does not look");
    d.pass(Duration::from_secs(31 * 60));
    d.look();
    let returned = d.status(owner);
    assert_eq!((returned.landed, returned.seen), (1, 0), "seen is the count at the previous sitting's last look");
    assert_eq!((returned.main, returned.seen_main), (1, 0));
    assert!(returned.previous.is_some());
    d.pass(Duration::from_secs(31 * 60));
    d.look();
    let after = d.status(owner);
    assert_eq!((after.landed, after.seen), (1, 1), "the sitting after has seen the landing");
}
