//! A change that has made all the tasks its authority allows holds, naming them and how to go on; a bare
//! release holds it again, and a release after more tasks are allowed lets it go on and land. A change with one
//! task left still asks for its review's repair; with none, it holds before the repair.
//! A port of `reviews.rs`'s `a_change_past_its_tasks_holds_naming_them`,
//! `a_bare_release_of_a_change_past_its_tasks_holds_it_again`, `a_release_with_more_tasks_lets_it_go_on`,
//! `one_task_left_admits_the_reviews_repair` and `no_tasks_left_holds_before_the_reviews_repair`.
//!
//! The port drops the hold's revisions, the made count and the requester's inbox: it reads the hold's words,
//! the tasks the change made, and the file in main.
use temper_engine_kit::{Act, Allow, Ask, CHANGE, D, Who, deploy};

#[track_caller]
fn held(d: &mut D, change: u64) -> String {
    String::from_utf8_lossy(&d.task(change).hold.expect("the change is held")).into_owned()
}

#[test]
fn a_change_past_its_tasks_holds_naming_them_and_a_release_with_more_lets_it_go_on() {
    let mut d = deploy();
    for reason in ["cannot read the pull", "cannot judge the diff", "still cannot read", "cannot read again", "no"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.allow(change, Allow { tasks: Some(6), ..Allow::default() });
    d.run_until_quiet();
    assert!(held(&mut d, change).contains("No verdict was recorded after 3 attempts."));
    // Its producer and three reviews are made; two of its six tasks remain, for two more reviews.
    d.release(change);
    d.run_until_quiet();
    let words = held(&mut d, change);
    assert!(words.contains("its 6 tasks are made"), "the hold names the tasks: {words}");
    assert!(words.contains(&format!("task cancel {change} REASON")), "the hold names the way out: {words}");
    assert_eq!(d.children(change).len(), 6, "a producer and five reviews: {:?}", d.children(change));
    d.release(change);
    d.run_until_quiet();
    let words = held(&mut d, change);
    assert!(words.contains("released without more tasks"), "a bare release holds again: {words}");
    assert_eq!(d.children(change).len(), 6, "no task was made");
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
    d.allow(change, Allow { tasks: Some(8), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.hold.is_none() && view.done, "the change went on and landed: {view:?}");
    assert_eq!(d.file(b"main", b"fix.md").as_deref(), Some(b"fixed".as_slice()));
}

#[test]
fn a_change_with_one_task_left_repairs_and_with_none_holds_before_its_repair() {
    for (tasks, repaired) in [(3, true), (2, false)] {
        let mut d = deploy();
        d.next(Who::Charter("reviewer"), Act::Verdict { pass: false, words: "repair the diff" });
        let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
        d.allow(change, Allow { tasks: Some(tasks), ..Allow::default() });
        d.run_until_quiet();
        let made = d.children(change).len();
        if repaired {
            assert_eq!(made, 3, "a producer, a review and the repair: {:?}", d.children(change));
            assert!(d.task(change).hold.is_none(), "the repair was admitted");
        } else {
            assert_eq!(made, 2, "a producer and a review, and no repair: {:?}", d.children(change));
            assert!(held(&mut d, change).contains("its 2 tasks are made"));
        }
        d.close();
    }
}
