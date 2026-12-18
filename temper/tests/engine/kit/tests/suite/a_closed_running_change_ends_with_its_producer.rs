//! A person closes a change whose producer runs: the producer's run stops, and the change and the producer end,
//! neither done.
//! A port of the client world's `task.rs` `a_delegate_closed_from_its_page_ends`.
//!
//! The port closes the change, the task a person closes from a goal's plan, and reads the pages of both: it
//! drops the confirmation that asks first and the record the ended task is kept in.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_closed_running_change_ends_with_its_producer() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add one.md").file("one.md", "one"));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let [producer] = d.children(change)[..] else { panic!("one producer: {:?}", d.children(change)) };
    assert!(!matches!(d.task(producer).phase, PhaseLine::Ended), "the producer runs");
    d.cancel(change);
    d.run_until_quiet();
    for task in [change, producer] {
        let view = d.task(task);
        assert!(matches!(view.phase, PhaseLine::Ended), "task {task} ended: {:?}", view.phase);
        assert!(!view.done && view.hold.is_none(), "task {task} ended cancelled: {view:?}");
    }
    assert_eq!(d.file(b"main", b"one.md"), None, "nothing landed");
    assert!(d.pulls().iter().all(|pull| pull.merged.is_none()), "no pull merged");
}
