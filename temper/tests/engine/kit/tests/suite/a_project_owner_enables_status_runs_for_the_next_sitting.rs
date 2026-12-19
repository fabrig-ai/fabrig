//! A project's status agent runs only once its owner enables it, and then at the next sitting's look.
//! A port of `status.rs`'s `a_project_owner_enables_runs_for_the_next_sitting`.
//!
//! The port drops the member's refused attempt, which `restored_starts.rs` makes through
//! `assert_member_cannot_enable_status_agent`, and the counts of tasks and runs: the document shows no run.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_project_owner_enables_status_runs_for_the_next_sitting() {
    let mut d = deploy();
    let owner = d.owner();
    d.work(&CHANGE, Ask::words("Small fix"));
    d.next_sitting();
    let off = d.status(owner);
    assert!(!off.agent_on);
    assert_eq!((off.written, off.writing), (None, false), "the project with the agent off writes no brief");

    d.enable_status_agent(owner).expect("the owner turns the agent on");
    let enabled = d.status(owner);
    assert!(enabled.agent_on);
    assert_eq!(enabled.written, None, "enabling alone writes nothing");
    d.next_sitting();
    let on = d.status(owner);
    assert!(on.written.is_some(), "the next sitting's look starts a run that writes the brief");
    assert_eq!(on.points.len(), 2);
}
