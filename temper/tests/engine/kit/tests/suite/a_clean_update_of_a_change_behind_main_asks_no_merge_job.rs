//! A change that falls behind main without conflicting is updated by the forge: no merge job is asked and no
//! agent runs beyond its producer and reviewer, though the deployment has the job.
//! A port of `merge_job/history.rs`'s `a_clean_update_records_no_merge_job_for_its_change`.
//!
//! The port drops the history's rows and the update's count: the unit tests of the job history and of the
//! change's step hold that only a conflict asks the job. It keeps what a person sees: the owner moves main
//! under the open change without touching its file, and the change lands with its file beside the owner's
//! with its delegates only a producer and a reviewer.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_clean_update_of_a_change_behind_main_asks_no_merge_job() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    let opened = d.pulls()[0].commit;
    d.push(b"main", "owner.md", "beside");
    d.run_until_quiet();
    assert_ne!(d.pulls()[0].commit, opened, "the pull's head moved: main was merged into it");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "its file landed");
    assert_eq!(d.file(b"main", b"owner.md").as_deref(), Some(b"beside".as_slice()), "beside the owner's");
    let kids = d.children(change);
    assert_eq!(kids.len(), 2, "only a producer and a reviewer, no merge job: {kids:?}");
    d.close();
}
