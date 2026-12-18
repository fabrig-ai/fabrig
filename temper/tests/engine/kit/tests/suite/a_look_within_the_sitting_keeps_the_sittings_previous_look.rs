//! A person's first look has no previous sitting; a look 31 minutes later opens a sitting whose previous look is
//! the first; a look 29 minutes after that keeps it, and the next one past the sitting moves it on.
//! A port of `status.rs`'s `a_second_entry_within_the_sitting_keeps_its_last_looked`.
//!
//! The port drops the row's own fields and the client's looks sent: it reads the document the person's page
//! draws, and `temper-client-domain`'s `a_second_entry_looks_again` tells the client's look.
use temper_engine_kit::{Duration, deploy};

#[test]
fn a_look_within_the_sitting_keeps_the_sittings_previous_look() {
    let mut d = deploy();
    d.look();
    assert_eq!(d.sitting().previous, None, "the first look has no previous sitting");
    d.pass(Duration::from_secs(31 * 60));
    d.look();
    let sitting = d.sitting();
    let previous = sitting.previous.expect("31 minutes opens a new sitting");
    d.pass(Duration::from_secs(29 * 60));
    d.look();
    assert_eq!(d.sitting(), sitting, "29 minutes keeps the previous sitting's last look");
    d.pass(Duration::from_secs(31 * 60));
    d.look();
    let moved = d.sitting().previous.expect("the next sitting");
    assert!(moved > previous, "a sitting past the last moves the previous look on");
}
