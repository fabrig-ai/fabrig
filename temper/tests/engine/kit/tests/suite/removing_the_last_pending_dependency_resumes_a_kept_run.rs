//! A chat kept by two changes, one landed, goes on when its person removes the other: the change it no longer
//! waits for is left at work.
//!
//! A port of `kept_change.rs`'s `removing_the_last_pending_dependency_resumes_the_parked_run`.
use temper_engine_kit::{Act, Ask, CHANGE, CHAT, Who, deploy};

#[test]
fn removing_the_last_pending_dependency_resumes_a_kept_run() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store"));
    d.next(Who::Task(chat), Act::Wait);
    d.next(Who::Task(chat), Act::Rest);
    let first = d.work(&CHANGE, Ask::words("First").file("first.md", "one"));
    let second = d.work(&CHANGE, Ask::words("Second").file("second.md", "two"));
    d.next(Who::Task(first), Act::Wait);
    d.next(Who::Task(second), Act::Wait);
    d.run_until_quiet();
    d.try_depend(chat, &[first, second]).expect("the chat waits for both");
    d.report_run(chat);
    d.resume(first);
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1, "the chat still waits for the second");
    d.try_depend(chat, &[first]).expect("the second is removed");
    d.run_until_quiet();
    assert!(d.runs(chat) > 1, "with nothing left to wait for, the chat goes on");
    assert!(!d.task(second).done, "the removed change is still at work");
}
