//! A close change the check refused and the person cancels holds its closer, naming it; a release makes a new close,
//! which passes, and the goal's work lands.
//!
//! A port of `goal_closer.rs`'s `a_closers_failed_close_change_holds_it_and_its_release_retries`. The port drops the
//! close job's refused delivery and its retries (the world's: a refused delivery is a wire fault the kit's worker
//! does not make), the goal's cancelling in place of the person's, the change's cause and the closer's rows.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, D, GOAL, Who, deploy_closing};

/// The project lands and closes once before its closer holds.
const ONCE: &[u8] = b"[landing]\nlanding_attempts = 1\n";

/// The close change held under the goal's closer, and the closer.
fn held_close(d: &mut D, goal: u64) -> (u64, u64) {
    for closer in d.children(goal) {
        for task in d.children(closer) {
            if d.task(task).hold.is_some() {
                return (closer, task);
            }
        }
    }
    panic!("no task under the goal's closer is held")
}

#[test]
fn a_closers_failed_close_holds_and_its_release_retries() {
    let mut d = deploy_closing();
    d.add_way(&[(b".temper/landing.toml", ONCE)]);
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.close_refuses(goal, &["test A::rules rule_00"]);
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.next(Who::Charter("goal"), Act::Wait); // The goal hears the hold and leaves it.
    d.run_until("the close is held", |d| d.runs(goal) == 2);
    let (closer, close) = held_close(&mut d, goal);
    d.cancel_task(close, "retry the close step");
    d.run_until("the closer holds", |d| d.task(closer).hold.is_some());
    let hold = d.task(closer).hold.expect("the closer is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains(&format!("the close step's change T{close} ended cancelled")), "{words}");
    assert_eq!(d.file(b"main", b"added.md"), None, "nothing landed while the closer holds");
    d.release(closer);
    d.run_until_quiet();
    let view = d.task(closer);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the closer ended done: {:?}", view.phase);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.children(closer).len(), 3, "the retry made a second close beside the cancelled one and the landing");
}
