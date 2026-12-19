//! A change story with the world's quiet-point checks on, closed by the restart oracle.
//!
//! The plainest story, a change with one file: the world inspects every quiet point, and a cold root compares
//! itself with the one that ran.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_story_passes_the_worlds_checks_and_restart_oracle() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done");
    assert_eq!(d.file(b"main", b"change.md").as_deref(), Some(b"words".as_slice()));
    d.close();
}
