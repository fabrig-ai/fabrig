//! A person moves a change's branch while its landing waits, its review approved: the change holds, and once released it reviews the
//! branch as the person left it and lands it, the person's file with it.
//! A port of `reviews.rs`'s `a_released_change_checks_its_moved_branch_afresh`.
//!
//! The port holds the landings (the operator's setting) so the change waits with its review approved, and reviews
//! by a project way's own gate: the stock way's named review spends its allowance once approved and holds the
//! moved change for it. It drops the fresh review's pinned head, the change's last head and its drift row: it
//! reads the hold, the reviews the change asks, and the files in main.
//! `a_released_moved_change_is_not_held_again_while_its_fresh_read_is_slow` stays, as it slows the forge's
//! branch read.
use temper_engine_kit::{Ask, D, Way, deploy};

const WAYS: &[u8] = br#"offer = ["reviewed"]
default = "reviewed"
[[defaults.sets]]
name = "everything"
patterns = ["**"]
[[defaults.rules]]
sets = ["everything"]
gates = ["safety"]
[tasks.safety]
executor = { agent = "safety" }
contract = "verdict"
lens = "data safety"
"#;
const REVIEWED: &[u8] = br#"headline = "Reviewed"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples as described in this project.\n";
const SAFETY: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview changes to how this project handles data.\n";

fn reviews(d: &mut D, change: u64) -> usize {
    let children = d.children(change);
    children.into_iter().filter(|child| d.task(*child).agent.as_deref() == Some(b"safety".as_slice())).count()
}

#[test]
fn a_released_change_checks_its_moved_branch_afresh() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/reviewed.toml", REVIEWED),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/safety.md", SAFETY),
    ]);
    d.script_as("safety", "reviewer");
    d.hold_landings(true);
    let change = d.work(&Way::project("reviewed"), Ask::words("Add a file").file("first.md", "one"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.run_until_quiet();
    let branch = d.pulls()[0].head.clone();
    d.push(&branch, "second.md", "a person's new diff");
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the moved branch holds the change");
    assert!(!hold.is_empty(), "the hold has its words");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing landed");
    let reviews_before = reviews(&mut d, change);
    d.release(change);
    d.run_until_quiet();
    assert_eq!(reviews(&mut d, change), reviews_before + 1, "the release asked a fresh review");
    d.hold_landings(false);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done && view.hold.is_none(), "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"a person's new diff".as_slice()));
}
