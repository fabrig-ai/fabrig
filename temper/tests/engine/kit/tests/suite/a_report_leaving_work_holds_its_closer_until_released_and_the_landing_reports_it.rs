//! A goal whose report names work it left holds its closer, saying so, before anything lands in main; once the
//! closer is released the goal lands and its report names the answers and the work left.
//!
//! A port of `goal_closes.rs`'s `a_closer_holds_before_stepping_on_work_left_uncut` and
//! `a_released_closer_lands_and_reports_the_work_left`. The port drops the restart between the hold and the release
//! (the closer policy's and the report's unit tests hold the hold, the release and the report's fields), the closer's
//! rows and the count of the goal's wakes, and the landed change's title and pull line in the report.
use temper_engine_kit::{Ask, D, GOAL, deploy_closing};

const REPORT: &str = "I landed the parser.\n\nAsked: causes\nthe cache was cold\nLeft: the switch, not yet cut.";

/// The closer of the goal, once it has made one: the goal's second child, after its change.
fn closer_of(d: &mut D, goal: u64) -> Option<u64> {
    let [_, closer] = d.children(goal)[..] else { return None };
    Some(closer)
}

#[test]
fn a_report_leaving_work_holds_its_closer_until_released_and_the_landing_reports_it() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Build the parser").file("parser.md", "one"));
    d.goal_reports(goal, REPORT);
    d.run_until("the closer", |d| closer_of(d, goal).is_some());
    let closer = closer_of(&mut d, goal).expect("the goal's closer");
    d.run_until("the closer holds", |d| d.task(closer).hold.is_some());
    let hold = d.task(closer).hold.expect("the closer is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("the goal's report leaves work undone: the switch, not yet cut."), "{words}");
    assert_eq!(d.file(b"main", b"parser.md"), None, "nothing landed while the closer holds");
    assert!(!d.task(goal).done, "the goal has not ended");

    d.release(closer);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"parser.md").as_deref(), Some(b"one".as_slice()), "the released closer landed it");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(
        result.contains(
            "\nAsked: causes\n  the cache was cold\nLeft by the goal: the switch, not yet cut.\nThe landing:"
        ),
        "{result}"
    );
}
