//! A project way's rule makes a change touching the protocol wait for an owner's sign-off, while a docs change
//! made after it lands without one.
//! A port of `rules_by_path.rs`'s `a_protocol_signoff_waits_outside_the_queue_while_docs_land_without_approval`.
//!
//! The port drops the queue's `ready_since`, the approvals panel's counts and the merge counter. It keeps what a
//! person sees: the protocol change's pull waits unmerged and its task is not done while the docs change is in
//! main, and the owner's approval of the pull lands it.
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
fn a_protocol_sign_off_waits_while_a_docs_change_lands() {
    let mut d = deploy();
    let owner = d.link_an_owner("ada");
    let way = d.add_rules(WAYS);
    let protocol = d.work(&way, Ask::words("Fix the protocol").file("src/protocol.c", "fixed"));
    d.run_until_quiet();
    assert!(!d.task(protocol).done, "the protocol change waits for a sign-off: {:?}", d.task(protocol).phase);
    assert_eq!(d.file(b"main", b"src/protocol.c"), None);
    let pull = d.pulls().last().expect("the protocol change's pull").number;

    let docs = d.work(&way, Ask::words("Add a note").file("docs/a.md", "a note"));
    d.run_until_quiet();
    assert!(d.task(docs).done, "the docs change lands without a sign-off: {:?}", d.task(docs).phase);
    assert_eq!(d.file(b"main", b"docs/a.md").as_deref(), Some(b"a note".as_slice()));
    assert!(!d.task(protocol).done, "the protocol change still waits");
    assert_eq!(d.file(b"main", b"src/protocol.c"), None);

    d.approve(pull, owner);
    assert!(d.task(protocol).done, "the owner's approval lands it: {:?}", d.task(protocol).phase);
    assert_eq!(d.file(b"main", b"src/protocol.c").as_deref(), Some(b"fixed".as_slice()));
    d.close();
}
