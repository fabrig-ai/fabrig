//! A run that meets a bound its host sets is held at once, and nothing tries it again.
//!
//! A port of `root_routes/exceeded.rs`'s `a_run_that_meets_a_bound_is_held_after_one_activation`. The port keeps
//! one bound of the nine, which the engine treats alike; the bounds' mapping is the host crate's.
use temper_engine_kit::{Act, Ask, Bound, CHAT, Duration, Who, deploy};

#[test]
fn a_run_that_meets_a_bound_is_held_after_one_activation() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Think it through"));
    d.next(Who::Task(chat), Act::Wait);
    d.run_until_quiet();
    d.exceeds(chat, Bound::Tools);
    assert!(d.task(chat).hold.is_some(), "held for the bound");
    d.pass(Duration::from_secs(60));
    assert!(d.task(chat).hold.is_some(), "still held a minute on");
    assert_eq!(d.runs(chat), 1, "no second run");
}
