//! A change whose producer failed, with no task left to make another, holds naming the tasks it has made; a
//! bare release holds it again, saying it was released without more.
//!
//! A port of `reviews.rs`'s `a_released_failed_producer_needs_another_task_and_a_second_release_holds_again`.
//!
//! The port drops the hold's revisions and the requester's inbox: it reads the hold's words and the tasks the
//! change made.
use temper_engine_kit::{Act, Allow, Ask, CHANGE, Who, deploy};

#[track_caller]
fn held(d: &mut temper_engine_kit::D, change: u64) -> String {
    String::from_utf8_lossy(&d.task(change).hold.expect("the change is held")).into_owned()
}

#[test]
fn a_failed_producer_released_with_no_task_left_holds_again_naming_the_tasks() {
    let mut d = deploy();
    d.next(Who::Charter("implementer"), Act::Fail("cannot finish the files"));
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.run_until_quiet();
    assert!(held(&mut d, change).contains("cannot finish the files"), "the failed producer holds its change");
    let made = d.children(change).len();
    d.allow(change, Allow { tasks: Some(1), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    let words = held(&mut d, change);
    assert!(words.contains("its 1 tasks are made"), "the hold names the tasks: {words}");
    assert!(words.contains(&format!("task cancel {change} REASON")), "the hold names the way out: {words}");
    assert_eq!(d.children(change).len(), made, "no replacement was made");
    d.release(change);
    d.run_until_quiet();
    let words = held(&mut d, change);
    assert!(words.contains("released without more tasks"), "a bare release holds again: {words}");
    assert_eq!(d.children(change).len(), made, "no replacement was made");
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
    d.close();
}
