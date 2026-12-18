//! A change waiting for a change that still runs is not held, however long it waits; once its own producer ends
//! with no head, it stalls.
//!
//! A port of `stall_hold.rs`'s `a_change_after_a_live_agent_waits_without_a_stall_then_stalls_after_its_producer_ends`
//! and the dependency case of `live_delegate.rs`. The port drops the goal and its report dependency: the first
//! change is the one still running, whose producer is left unanswered until the story lets it deliver. It
//! drops the world check of the stall clock starting at the dependency's end
//! (`a_producer_with_no_head_counts_its_stall_from_its_last_dependencys_end` stays), and the live producer's own
//! case, told by `a_live_producer_past_the_stall_delivers_and_lands`.
use temper_engine_kit::{Act, Ask, CHANGE, Duration, Who, deploy};

#[test]
fn a_change_waits_while_its_producer_runs_then_stalls_once_it_ends() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("First").file("first.md", "one"));
    let second = d.work(&CHANGE, Ask::words("Second").after(&[first]));
    d.next(Who::Task(first), Act::Wait);
    d.next(Who::Task(second), Act::NoPush);
    d.run_until_quiet();
    let stall = d.world().env.limits.forge.change_policy.stall;
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    assert_eq!(d.task(second).hold, None, "the second change waits for the first, with no stall");
    assert!(d.children(second).is_empty(), "its producer has not started");
    d.resume(first);
    d.run_until_quiet();
    assert_eq!(d.children(second).len(), 1, "its producer started once the first change landed");
    assert_eq!(d.task(second).hold, None, "the stall counts from the producer's end");
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    let hold = d.task(second).hold.expect("the second change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.to_lowercase().contains("stall"), "the hold names the stall: {words}");
}
