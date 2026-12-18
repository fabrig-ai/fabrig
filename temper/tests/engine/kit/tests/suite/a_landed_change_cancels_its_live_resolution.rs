//! A change whose resolution is still running when its pull is merged ends done, and its resolution is cancelled.
//!
//! A port of `completed_change.rs`'s `a_landed_change_cancels_its_live_resolution`. The port drops the forge hint
//! sent by hand and the resolution's phase while it is told to stop; `a_no_change_completion_cancels_its_live_delegate`
//! stays with the world's tests, which restore a forge snapshot no page shows.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy_with};

#[test]
fn a_landed_change_cancels_its_live_resolution() {
    let mut d = deploy_with(|limits| limits.merge_kind = false);
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("file", "the change")]));
    d.next(Who::Charter("implementer"), Act::Wait); // The resolution stays live.
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.run_until("the resolution runs", |d| d.children(change).len() == 3);
    let resolution = d.children(change)[2];
    d.run_until("the resolution's run", |d| d.runs(resolution) == 1);
    // The owner resolves the conflict in the change's branch and merges its pull, as the resolution had to.
    let branch = d.branch_of(change).expect("the change's branch");
    d.push(&branch, "file", "the owner");
    d.push(&branch, "resolved", "kept");
    let pull = d.pulls()[0].number;
    d.merge_pull(pull);
    d.worker_stops(resolution);
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    let stopped = d.task(resolution);
    assert!(matches!(stopped.phase, PhaseLine::Ended) && !stopped.done, "the resolution ended cancelled: {stopped:?}");
    d.close();
}
