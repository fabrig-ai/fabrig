//! A goal's tier checks the goal's own branch as its changes land in it, and tells the goal when it is red: the
//! tests that fail, the run that shows them and the end of the failed job's log, in news that wakes the goal.
//! A port of `goal_tier.rs`'s `a_red_of_the_goal_tier_reaches_the_goal_as_news`,
//! `changes_into_a_goal_branch_are_cleared_as_they_land`, `a_repair_into_the_goal_branch_turns_it_green` and
//! `a_goals_close_ends_its_branchs_following`.
//!
//! The port drops the span's pacing, the second change that keeps the red (news that does not wake the goal),
//! the repair that turns the tier green and the close that ends the following: they are the forge step's, in
//! `tests/tiers/goals.rs`, and the news words' are the vocabulary's. It keeps what the goal and the forge show of
//! a goal's red: the goal's change lands in its branch and not in main, the tier runs the branch's tip whole and
//! again for the tests that failed, and the goal hears which tests are new, with the run and the job's log.
use temper_engine_kit::{Ask, FAILING, GOAL, deploy_goal_tiered};

#[test]
fn a_goals_tier_tells_its_goal_the_red_of_its_branch() {
    let mut d = deploy_goal_tiered();
    let goal = d.work(&GOAL, Ask::words("Break a test").file("failures", FAILING));
    let branch = format!("temper/{goal}/g{goal}");
    // The goal's change lands in its branch; the goal's own landing waits, so the goal goes on working.
    d.run_until("the change landed in the goal's branch", |d| d.file(branch.as_bytes(), b"failures").is_some());
    d.hold_landings(true);
    let news = d.pass_until_goal_tier_is_red(goal);

    let tip = d.tip(branch.as_bytes()).expect("the goal's branch");
    assert_eq!(d.file(b"main", b"failures"), None, "the change is not in main");
    let [red] = news.as_slice() else { panic!("one red: {news:?}") };
    let short = d.short_commit(tip);
    let said = format!(
        "Red on {branch}: tier goal run 1 at {short}: 2 new, 0 still failing.\nnew: suite.alpha\nnew: suite.beta\nRun: "
    );
    assert!(red.starts_with(&said), "{red}");
    assert!(red.contains("\nEnd of job test's log:\n"), "{red}");

    let runs = d.goal_tier_runs();
    let [whole, again] = runs.as_slice() else { panic!("a whole run and one for the failed tests: {runs:?}") };
    assert_eq!((whole.commit, whole.passed, whole.only.as_deref()), (tip, Some(false), None));
    assert_eq!((again.commit, again.passed, again.only.as_deref()), (tip, Some(false), Some(FAILING)));
    assert!(red.contains(&format!("/runs/{}\n", again.number)), "the news names the run that confirmed it: {red}");
    assert_eq!(d.tier_runs().len(), 1, "main's tier has only its baseline");
}
