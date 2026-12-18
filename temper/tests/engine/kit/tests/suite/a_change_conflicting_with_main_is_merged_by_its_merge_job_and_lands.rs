//! A change whose file conflicts with main is settled by its merge job, with no agent, and lands.
//! A port of `merge_job.rs`'s `a_conflict_into_a_goal_branch_is_settled_by_the_merge_job_and_merges` and
//! `an_update_conflict_goes_to_the_merge_job_before_a_resolution`.
//!
//! The port drops the job's spec, its checkout and its hook ceiling, the optimistic merge the forge refused,
//! and the fixture's goal branch: the stock `change` way updates its branch from main, which is where the
//! conflict meets the merge job. It keeps what a person sees: the owner moves main under the change, a job and
//! no further run settles it, and the change lands with its file beside the owner's.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_conflicting_with_main_is_merged_by_its_merge_job_and_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.push(b"main", "owner.md", "beside");
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "the merge kept its file");
    assert_eq!(d.file(b"main", b"owner.md").as_deref(), Some(b"beside".as_slice()), "and the owner's");
    let kids = d.children(change);
    let [_producer, _reviewer, job] = kids.as_slice() else { panic!("a producer, a reviewer and a job: {kids:?}") };
    assert!(d.task(*job).done, "the merge job ended done");
    assert_eq!(d.runs(*job), 0, "no agent resolved it");
    d.close();
}
