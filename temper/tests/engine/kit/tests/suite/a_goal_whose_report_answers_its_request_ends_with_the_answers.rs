//! A goal whose report answers what its request asked ends with the answers, set out above the landing's news; a
//! report that answers nothing leaves them out.
//!
//! A port of `goal_closes.rs`'s `a_goal_whose_report_answers_its_request_ends_with_the_answers` and
//! `a_goal_whose_report_answers_nothing_ends_as_before`. The port drops the list of landed changes and its
//! "Left: none given" line (the kit's goal starts its changes without naming them in a landing), and the restart.
use temper_engine_kit::{Ask, D, GOAL, deploy_closing};

/// The result of a goal that wrote this report and whose one change landed.
fn result_of(report: &str) -> String {
    let mut d: D = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Build the parser").file("parser.md", "one"));
    d.goal_reports(goal, report);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned()
}

#[test]
fn a_goal_whose_report_answers_its_request_ends_with_the_answers() {
    let result = result_of(
        "I landed it.\n\nAsked: the parser's figures.\nparse: 41 ms before, 12 ms after\nallocations: 310 before, 96 after\n\nRisk: none.",
    );
    assert!(
        result.contains(
            "\nAsked: the parser's figures.\n  parse: 41 ms before, 12 ms after\n  allocations: 310 before, 96 after\nThe landing:"
        ),
        "{result}"
    );
}

#[test]
fn a_goal_whose_report_answers_nothing_ends_as_before() {
    let result = result_of("I landed the parser.");
    assert!(!result.contains("Asked:"), "{result}");
    assert!(result.contains("The landing:"), "{result}");
}
