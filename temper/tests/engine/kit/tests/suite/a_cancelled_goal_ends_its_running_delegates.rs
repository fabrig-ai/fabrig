//! A person cancels a goal while its change and the change's producer run: all three end, none done, and
//! nothing lands.
//! A port of the client world's `task.rs` `a_goal_cancelled_from_its_page_ends_its_delegates`.
//!
//! The port tells the cancel as the page sends it and reads each task's page: it drops the confirmation that
//! asks before the cancel, which the client's step tests carry.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

#[test]
fn a_cancelled_goal_ends_its_running_delegates() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add one.md").file("one.md", "one"));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let [change] = d.children(goal)[..] else { panic!("one change: {:?}", d.children(goal)) };
    let [producer] = d.children(change)[..] else { panic!("one producer: {:?}", d.children(change)) };
    for task in [goal, change, producer] {
        assert!(!matches!(d.task(task).phase, PhaseLine::Ended), "task {task} is live");
    }
    d.cancel(goal);
    d.run_until_quiet();
    for task in [goal, change, producer] {
        let view = d.task(task);
        assert!(matches!(view.phase, PhaseLine::Ended), "task {task} ended: {:?}", view.phase);
        assert!(!view.done, "task {task} ended cancelled, not done: {view:?}");
    }
    assert_eq!(d.file(b"main", b"one.md"), None, "nothing landed");
}
