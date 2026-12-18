//! A branch a person pushed is taken as it is: its pull carries the person's words, their source branch stays
//! where it was, and the pull lands the file in main.
//! A port of `opened_panel.rs`'s `a_persons_pushed_branch_is_taken_and_shown_through_its_pull_request`.
//!
//! The port drops the watched panel's steps, the reads and writes the taking makes, the branch read count and the
//! absence of a producing task: the world's `opened` tests decide those. It tells what the pull shows.
use temper_engine_kit::{Ask, LAND, deploy};

const BRIEF: &str = "Fix the docs\n\nKeep the examples current.";

#[test]
fn a_persons_pushed_branch_is_taken_and_lands_through_its_pull() {
    let mut d = deploy();
    d.hold_landings(true);
    let task = d.work(&LAND, Ask::words(BRIEF).branch("docs/x").file("docs", "Fixed docs"));
    d.run_until_quiet();
    let source = d.tip(b"docs/x").expect("the person's branch");
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert_eq!(pull.base.as_ref(), b"main");
    assert_eq!(pull.commit, source, "the pull holds the person's commit");
    assert_ne!(pull.head.as_ref(), b"docs/x", "the change has a branch of its own");
    assert_eq!(d.pull_title(pull.number).as_ref(), b"Fix the docs");
    assert!(!d.task(task).done, "the change waits for its landing");
    assert_eq!(d.file(b"main", b"docs"), None);
    d.hold_landings(false);
    d.run_until_quiet();
    assert!(d.task(task).done, "the pull landed: {:?}", d.task(task).phase);
    assert_eq!(d.file(b"main", b"docs").as_deref(), Some(b"Fixed docs".as_slice()));
    assert_eq!(d.tip(b"docs/x"), Some(source), "the person's branch is left as it was");
}
