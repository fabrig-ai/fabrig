//! A task cannot be made to wait for one that already waits for it, however far round: the amendment is refused
//! naming the circle, and the task goes on as it was.
//!
//! A port of `added_deps.rs`'s `a_three_task_wait_circle_is_refused`; the rule is the jig tasks world's
//! `amendment_circles_name_the_new_waiter_then_its_dependencies_in_order`.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_circle_of_waits_is_refused() {
    let mut d = deploy();
    let [first, second, third] = ["First", "Second", "Third"].map(|words| {
        let change = d.work(&CHANGE, Ask::words(words).file("change.md", "words"));
        d.next(Who::Task(change), Act::Wait);
        change
    });
    d.try_depend(first, &[second]).expect("the first waits for the second");
    d.try_depend(second, &[third]).expect("the second waits for the third");
    let refused = d.try_depend(third, &[first]).expect_err("the third would close the circle");
    assert!(refused.contains("Circle"), "the refusal names the circle: {refused}");
    d.run_until_quiet();
    let phase = d.task(third).phase;
    assert!(!format!("{phase:?}").contains("Waiting"), "the third waits for nothing: {phase:?}");
}
