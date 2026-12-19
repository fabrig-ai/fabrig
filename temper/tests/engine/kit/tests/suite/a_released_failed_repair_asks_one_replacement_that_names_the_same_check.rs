//! A CI repair that fails holds its change; released, the change asks one replacement repair that names the same
//! failed check, and the replacement's failure holds it again. Nothing lands while the head is red.
//!
//! A port of `repair_cancel.rs`'s `a_released_failed_repair_receives_the_job_log_again_and_merges_nothing`. The port
//! drops the pull request's job log, which the repair's brief reads (the forge domain's brief tests keep it), and the
//! repair count: it reads the repair task's words as its page shows them, the tasks the change made, its hold and
//! main.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_released_failed_repair_asks_one_replacement_that_names_the_same_check() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("first.md", "one")]));
    d.next(Who::Task(change), Act::Fail("try a different approach"));
    d.next(Who::Task(change), Act::Fail("try a different approach"));
    d.run_until_quiet();
    let [_producer, repair] = d.children(change)[..] else {
        panic!("a producer and a repair: {:?}", d.children(change))
    };
    let first = d.repair_words(change).expect("the repair's words");
    assert!(first.starts_with(b"Repair CI at "), "{}", String::from_utf8_lossy(&first));
    assert!(String::from_utf8_lossy(&first).contains("build"), "the repair names the failed check");
    let hold = d.task(change).hold.expect("the failed repair holds its change");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains(&format!("its repair, task {repair}")), "{words}");
    assert!(words.contains("try a different approach"), "{words}");

    d.release(change);
    d.run_until_quiet();
    let [_producer, _repair, replacement] = d.children(change)[..] else {
        panic!("exactly one replacement asked: {:?}", d.children(change))
    };
    assert!(replacement > repair);
    assert_eq!(d.repair_words(change), Some(first), "the replacement names the same failed check");
    let hold = d.task(change).hold.expect("the replacement's failure holds the change again");
    assert!(String::from_utf8_lossy(&hold).contains(&format!("its repair, task {replacement}")));
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing landed at a red head");
    assert!(d.pulls().iter().all(|pull| pull.merged.is_none()), "no pull merged");
    d.close();
}
