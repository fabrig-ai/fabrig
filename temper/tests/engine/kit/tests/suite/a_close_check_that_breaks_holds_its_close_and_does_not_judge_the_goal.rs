//! A close check whose answer is past the bound a result may have holds the close, saying the check broke and judged
//! nothing.
//! A port of `goal_closes.rs`'s `a_close_result_past_eight_kib_is_broke`.
//!
//! The port drops the answer's exact size (one byte past 8 KiB), the close's recorded tips and its cause: a
//! person sees the close change held, naming the check's break. The kit's check refuses with one failure as long
//! as the goal needs: the same oversized refusal is the answer of every attempt, including each retry the
//! project's bound for an invalid answer allows.
use temper_engine_kit::{Ask, D, Duration, GOAL, deploy_closing};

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
fn a_close_check_that_breaks_holds_its_close_and_does_not_judge_the_goal() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    let retries = d.world().env.limits.tasks.retries.invalid.retries;
    let oversized = format!("test {}", "x".repeat(9000));
    for _ in 0..=retries {
        d.close_refuses(goal, &[&oversized]);
    }
    d.run_until_quiet();
    d.pass(Duration::from_secs(600));
    let close = held_under(&mut d, goal);
    let hold = d.task(close).hold.expect("the close is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("the close check broke and didn't judge the goal: "), "{words}");
    assert!(!d.task(goal).done, "the goal is not judged: {:?}", d.task(goal).result);
}
