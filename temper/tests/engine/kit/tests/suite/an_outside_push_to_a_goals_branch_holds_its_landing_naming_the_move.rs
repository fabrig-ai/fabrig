//! Someone pushes to a goal's branch outside the goal: the goal holds, naming the branch and the move, the hold
//! reaches its person's Needs you, and releasing it lets the landing go on with the pushed file kept.
//! A port of `goal_landing.rs`'s `a_move_of_the_goal_branch_by_another_identity_holds_its_landing_for_drift`.
//!
//! The port drops the forge's drift account, the landing's pull and merge counts and the branch read sent
//! before the move: the kit holds the landings, pushes as the owner and reads what the goal's page and Needs
//! you show. The move comes while the landings wait, so the drift is found as the landing goes on.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, NeedKind, deploy};

#[test]
fn an_outside_push_to_a_goals_branch_holds_its_landing_naming_the_move() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    let branch = format!("temper/{goal}/g{goal}");
    d.hold_landings(true);
    d.run_until_quiet();
    d.push(branch.as_bytes(), "outside.md", "pushed");
    d.hold_landings(false);
    d.run_until_quiet();
    let hold = d.task(goal).hold.expect("the goal is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("drifted"), "the hold names the drift: {words}");
    assert!(words.contains(&branch), "the hold names the branch: {words}");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing landed over the move");
    let needs = d.needs();
    let need =
        needs.iter().find(|need| need.task == goal).unwrap_or_else(|| panic!("Needs you lacks the goal: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(need.words, hold, "the need carries the hold's words");
    d.release(goal);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the released goal lands: {:?}", view.phase);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.tip(branch.as_bytes()), None, "the goal's branch is gone");
}
