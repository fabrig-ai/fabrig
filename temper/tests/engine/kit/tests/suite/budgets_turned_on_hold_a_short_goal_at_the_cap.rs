//! With budgets off a goal whose budget cannot fund a run still runs at the most a run may spend; once the owner
//! turns budgets on, the same goal is held for its budget.
//! A port of `roots/budgets.rs`'s `a_fresh_deployment_runs_a_short_goal_at_the_cap` and
//! `the_owner_turns_budgets_on_at_the_next_run`.
//!
//! The port drops the restart that keeps budgets on (`a_restart_keeps_budgets_on_and_holds_a_short_goal` stays in
//! the world) and the run's raw turn spending the cap: the kit's run spends what its default does.
use temper_engine_kit::{Ask, Budgets, GOAL, deploy};

const SHORT: u64 = 1;

#[test]
fn budgets_turned_on_hold_a_short_goal_at_the_cap() {
    let mut d = deploy();
    let running = d.work(&GOAL, Ask::words("Read the examples").budget(SHORT));
    d.run_until_quiet();
    let view = d.task(running);
    assert!(view.done, "budgets off: the short goal ran to its end: {:?}", view.result);
    d.budgets(Budgets::On);
    let short = d.work(&GOAL, Ask::words("Read the examples again").budget(SHORT));
    d.run_until_quiet();
    let hold = d.task(short).hold.expect("budgets on: the short goal is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.to_lowercase().contains("budget"), "{words}");
}
