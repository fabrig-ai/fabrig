//! A change whose pull is behind main when it opens takes main's commit before it lands, with no agent.
//! A port of `update_first.rs`'s `a_change_opened_behind_its_base_is_updated_before_its_ci_concludes`.
//!
//! The port drops the early-start goal fixture, the pending status the first head had, the update's count and
//! its `Updating`/`Checking` states, and the forge's merge write. It keeps what a person sees: the owner moves
//! main under the open change without touching its file, the change is updated by the forge and not by a run,
//! and it lands with its file beside the owner's.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_opened_behind_main_is_updated_before_it_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    let opened = d.pulls()[0].commit;
    d.push(b"main", "owner.md", "beside");
    d.run_until_quiet();
    assert_ne!(d.pulls()[0].commit, opened, "the pull's head moved: main was merged into it");
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "its file landed");
    assert_eq!(d.file(b"main", b"owner.md").as_deref(), Some(b"beside".as_slice()), "beside the owner's");
    let kids = d.children(change);
    let runs: Vec<_> = kids.iter().map(|kid| d.runs(*kid)).collect();
    assert_eq!(runs.iter().sum::<usize>(), 2, "only its producer and reviewer ran: {kids:?} ran {runs:?}");
    d.close();
}
