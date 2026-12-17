//! A change whose producer never answers stalls: its task is held for it, and the hold reaches the person.
//! A port of `stall_hold.rs`'s `a_stalled_change_with_no_goal_reaches_its_persons_inbox`.
//!
//! The port drops the custom `builder` way and the stop at its end: the stock `change` way runs with the kit's
//! scripted agents. Its producer ends with its change and pushes nothing, as `waiting(.., ci: false)` has it: a
//! producer left unanswered (`Act::Wait`) is live, and a change with a live producer never stalls. It also
//! drops the goal-less inbox of escalations: the hold shows in Needs you.
use temper_engine_kit::{Act, Ask, CHANGE, Duration, NeedKind, Who, deploy};

#[test]
fn a_stalled_change_holds_and_reaches_its_persons_needs() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Small fix"));
    d.next(Who::Charter("implementer"), Act::NoPush);
    let stall = d.world().env.limits.forge.change_policy.stall;
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.to_lowercase().contains("stall"), "the hold names the stall: {words}");
    let needs = d.needs();
    let need = needs
        .iter()
        .find(|need| need.task == change)
        .unwrap_or_else(|| panic!("Needs you lacks the change: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(need.words, hold, "the need carries the hold's words");
}
