//! A conflict the merge job leaves goes to a resolution run, which merges and lands the change. Without a merge
//! job a conflict goes straight to the resolution.
//! A port of `merge_job.rs`'s `a_conflict_the_merge_job_leaves_goes_to_a_resolution` and
//! `without_a_merge_job_a_conflict_goes_to_a_resolution`.
//!
//! The port drops the resolution's brief (its words, the settled account, the deleted file's rule) and the job's
//! checkout. It keeps what a person sees: the resolution is a run of the change, and the change lands.
use temper_engine_kit::{Act, Ask, CHANGE, D, NeedKind, Who, deploy, deploy_with};

/// A change conflicting with main, until it ends; the ids of its delegates.
fn conflicted(mut d: D) -> (D, u64, Vec<u64>) {
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "the merge kept its file");
    let kids = d.children(change);
    (d, change, kids)
}

#[test]
fn a_conflict_the_merge_job_leaves_is_resolved_and_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.next(Who::Task(change), Act::Leave);
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "the merge kept its file");
    let kids = d.children(change);
    let [_producer, _reviewer, job, resolution] = kids.as_slice() else { panic!("four delegates: {kids:?}") };
    assert_eq!(d.runs(*job), 0);
    assert_eq!(d.runs(*resolution), 1, "a run resolved what the job left");
    d.close();
}

#[test]
fn without_a_merge_job_a_conflict_goes_to_a_resolution() {
    let (d, _, kids) = conflicted(deploy_with(|limits| limits.merge_kind = false));
    let [_producer, _reviewer, resolution] = kids.as_slice() else { panic!("three delegates: {kids:?}") };
    assert_eq!(d.runs(*resolution), 1, "a run resolved the conflict");
    d.close();
}

#[test]
fn a_resolution_that_fails_for_good_holds_the_change_and_reaches_its_persons_needs() {
    let mut d = deploy_with(|limits| limits.merge_kind = false);
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    // The change's producer delivers; the resolution, the next implementer, fails.
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("file", "the change")]));
    d.next(Who::Charter("implementer"), Act::Fail("the conflicting requirements cannot both hold"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    let shown = String::from_utf8_lossy(&hold);
    assert!(shown.contains("the conflicting requirements cannot both hold"), "the hold has the words: {shown}");
    assert!(shown.contains("resolution"), "the hold names its resolution: {shown}");
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task == change).unwrap_or_else(|| panic!("no need: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the owner".as_slice()), "the change did not land");
    d.close();
}
