//! A goal that waits for another under a milestone has no run until the first goal has ended.
//!
//! A port of `milestones.rs`'s `a_milestones_dependent_goal_starts_when_the_first_ends_at_its_landing`. The port
//! drops the tier runs and their judgements (the stock deployment runs none here), the held-back landing the
//! original steps through by hand, and its checks of the first goal's landing words and of the tier's
//! sequence. It keeps the order: the second goal is not run before the first is done, and then both land.
use temper_engine_kit::{Ask, GOAL, MILESTONE, deploy};

#[test]
fn a_milestones_dependent_goal_starts_when_the_first_ends() {
    let mut d = deploy();
    let milestone = d.work(&MILESTONE, Ask::words("Two goals"));
    let first = d.work(&GOAL, Ask::words("Add the first file").file("a.md", "first").into(milestone));
    let second =
        d.work(&GOAL, Ask::words("Wait for the first goal").file("b.md", "second").into(milestone).after(&[first]));
    d.run_until("the first goal is done", |d| d.task(first).done);
    assert_eq!(d.runs(second), 0, "the dependent goal has had no run");
    d.run_until_quiet();
    assert!(d.task(first).done, "the first goal ended done");
    assert!(d.task(second).done, "the second goal ended done");
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"first".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"second".as_slice()));
}
