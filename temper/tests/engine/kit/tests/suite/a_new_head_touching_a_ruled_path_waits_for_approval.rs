//! A person's push to a change's branch is held as drift until the owner accepts it, and when the new head
//! touches a ruled path the change then waits for an owner's approval; the docs head before it asked none.
//! A port of `rules_by_path.rs`'s `a_new_head_touching_the_header_waits_for_approval`.
//!
//! The port drops the approvals panel's rows, the merge counter and the absence of an agent review. It keeps
//! what a person sees: the change holds on the moved branch, releasing the hold leaves it waiting on its pull,
//! and the owner's approval lands it with the header in main.
use temper_engine_kit::{Ask, deploy};

const WAYS: &[u8] = br#"offer = ["coordinate"]
default = "coordinate"
[[defaults.sets]]
name = "protocol"
patterns = ["include/vsr.h", "src/protocol.*"]
[[defaults.rules]]
sets = ["protocol"]
ci = true
up_to_date = true
approvals = [{ role = 0, people = 1, freshness = "clean" }]
"#;
#[test]
fn a_new_head_touching_a_ruled_path_waits_for_approval() {
    let mut d = deploy();
    let owner = d.link_an_owner("ada");
    let way = d.add_rules(WAYS);
    let change = d.work(&way, Ask::words("Add a note").file("docs/a.md", "a note"));
    d.ci_queued(change);
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    let branch = d.pulls()[0].head.clone();
    d.push(&branch, "include/vsr.h", "header");
    d.run_until_quiet();
    assert!(d.task(change).hold.is_some(), "the person's push holds the change: {:?}", d.task(change).phase);

    d.release(change);
    d.run_until_quiet();
    assert!(!d.task(change).done, "the header waits for a sign-off: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", b"include/vsr.h"), None);
    d.approve(d.pulls()[0].number, owner);
    assert!(d.task(change).done, "the owner's approval lands it: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", b"include/vsr.h").as_deref(), Some(b"header".as_slice()));
    d.close();
}
