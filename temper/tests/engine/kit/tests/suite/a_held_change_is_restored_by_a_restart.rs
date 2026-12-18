//! A change held for its tasks is held again after the deployment restarts over its store: its page reads the
//! same hold, and a release with more tasks lets it go on and land.
//! A port of `hold_commands.rs`'s `a_held_goals_projection_opens_in_a_fresh_root`.
//!
//! The port drops the size of the held phase against the result bound: it reads the page's phase and hold.
use temper_engine_kit::{Allow, Ask, CHANGE, deploy};

#[test]
fn a_held_change_is_restored_by_a_restart() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.allow(change, Allow { tasks: Some(0), ..Allow::default() });
    d.run_until_quiet();
    let before = d.task(change);
    assert!(before.hold.is_some(), "no task is allowed: {before:?}");
    d.restart();
    assert_eq!(d.task(change), before, "the restarted root reads the same held change");
    d.allow(change, Allow { tasks: Some(8), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    assert!(d.task(change).done, "the restored change went on and landed");
    assert_eq!(d.file(b"main", b"fix.md").as_deref(), Some(b"fixed".as_slice()));
}
