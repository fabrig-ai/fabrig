//! A goal's close command refuses its branch: the close change holds, its hold names every failure in the check's
//! order, and the goal is woken once, not again while it waits.
//!
//! A port of `goal_closes.rs`'s `a_refused_close_holds_and_wakes_its_goal_once` and
//! `a_close_refusal_holds_all_failures_in_check_order`. The port drops the close change's rows (its state, its cause
//! and its recorded tips), the job's retries and the goal's inbox words; the listing's own cases (what does not
//! fit, the nine failures at the wake, the result's "more" count, a result past 8 KiB or naming no failure) are
//! the closer step's: see `temper-engine-domain-forge-closer`'s `report.rs` tests.
use temper_engine_kit::{Act, Ask, D, Duration, GOAL, Who, deploy_closing};

const FAILURES: [&str; 3] = ["test A::rules rule_00", "test B::world rule_01", "test A::fuzzy rule_02"];

/// The task a goal's closer holds: its close change.
fn held_under(d: &mut D, goal: u64) -> u64 {
    for closer in d.children(goal) {
        for task in d.children(closer) {
            if d.task(task).hold.is_some() {
                return task;
            }
        }
    }
    panic!("no task under the goal's closer is held")
}

#[test]
fn a_refused_close_holds_naming_its_failures_and_wakes_the_goal_once() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.close_refuses(goal, &FAILURES);
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.next(Who::Charter("goal"), Act::Wait); // The wake is heard and left, so it is not reminded.
    d.run_until("the goal is woken", |d| d.runs(goal) == 2);
    let close = held_under(&mut d, goal);
    let hold = d.task(close).hold.expect("the close is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("the close check refused the goal's branch at "), "{words}");
    assert!(
        words.contains(&format!(": {}; it checks again once the goal's branch or main moves", FAILURES.join(", "))),
        "{words}"
    );
    d.pass(Duration::from_secs(3600));
    assert_eq!(d.runs(goal), 2, "the goal was woken once");
    assert_eq!(d.task(close).hold.as_deref(), Some(hold.as_ref()), "the hold stands");
}
