//! A change whose authority allows no further depth holds, naming the depth, when it is released to ask for a
//! review again.
//! A port of `reviews.rs`'s `a_change_past_its_depth_holds_naming_it`.
//!
//! The port drops the hold's revisions and the requester's inbox: it reads the hold's words.
use temper_engine_kit::{Act, Allow, Ask, CHANGE, Who, deploy};

#[test]
fn a_change_past_its_depth_holds_naming_it() {
    let mut d = deploy();
    for reason in ["cannot read the pull", "cannot judge the diff", "still cannot read"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.run_until_quiet();
    assert!(d.task(change).hold.is_some(), "three failed reviews hold the change");
    d.allow(change, Allow { depth: Some(0), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held again");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("its depth is used"), "the hold names the depth: {words}");
    assert_eq!(d.children(change).len(), 4, "no task was made");
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
}
