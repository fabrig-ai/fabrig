//! A change of a goal that stalls holds, and its goal is told; the goal does not decide, so the hold passes up to
//! the person's Needs you.
//!
//! A port of `stall_hold.rs`'s `a_stalled_change_holds_its_task_and_wakes_its_idle_goal` and
//! `an_undecided_stall_passes_up_to_a_person`. The port drops the goal's live run (it hears the escalation
//! without a new run: `a_stalled_change_reaches_its_goals_live_run` stays, as it reads the worker's delivered
//! messages) and the escalation's entry and revision: the goal's waking shows as a new run of the goal, and the
//! person's inbox as Needs you.
use temper_engine_kit::{Act, Ask, Duration, GOAL, NeedKind, Who, deploy};

#[test]
fn a_stalled_change_in_a_goal_reaches_its_goal() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::NoPush);
    d.run_until_quiet();
    let [change] = d.children(goal)[..] else { panic!("the goal's change: {:?}", d.children(goal)) };
    let before = d.runs(goal);
    let limits = d.world().env.limits;
    d.pass(limits.forge.change_policy.stall.saturating_add(Duration::from_secs(60)));
    let hold = d.task(change).hold.expect("the change is held");
    assert!(String::from_utf8_lossy(&hold).to_lowercase().contains("stall"), "the hold names the stall");
    assert!(d.runs(goal) > before, "the goal's run was woken by the stall");
    assert!(d.needs().iter().all(|need| need.task != change), "the goal holds the stall, not yet the person");
    d.pass(limits.tasks.escalation_stall.saturating_add(Duration::from_secs(60)));
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task == change).unwrap_or_else(|| panic!("Needs you lacks it: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(need.words, hold, "the need carries the hold's words");
}
