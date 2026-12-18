//! A change that lands while a run of the tier is judging an earlier landing is not cleared by that run, which
//! began before it: the next run covers it, and its result names that run. Each result names its run before the
//! words of its landing.
//! A port of `tiers.rs`'s `two_landings_during_one_run_clear_in_the_next` and
//! `both_landing_results_name_the_run_that_cleared_them`.
//!
//! The port starts the changes as changes, not through a chat's tool. The world's two landings both wait for the
//! baseline's run and are cleared together by one run, which the kit cannot tell: its baseline has ended, so
//! the first landing starts a run of its own and the second lands during it. The port drops the dispatch's landings
//! and the tier task's words ("green, cleared 2 landings"): a person sees the changes' pages and the forge's
//! runs. It keeps the story: two runs, each at a landing's merge, in the order the landings came, the first
//! clearing the first landing and the second the later one.
use temper_engine_kit::{Ask, CHANGE, deploy_tiered};

#[test]
fn two_landings_during_one_run_are_cleared_by_the_next() {
    let mut d = deploy_tiered();
    let changes = [
        d.work(&CHANGE, Ask::words("First fix").file("file", "first fix")),
        d.work(&CHANGE, Ask::words("Second fix").file("other", "second fix")),
    ];
    d.run_until_quiet();
    d.play_tier_runs();
    let mut by_run = [None, None];
    for change in changes {
        let result = d.task(change).result.expect("a cleared change has its result");
        let words = String::from_utf8_lossy(&result);
        let landed = words.find("Landed:").expect("the result names the landing");
        let at = (2..=3).find(|run| words.find(&format!("Cleared by slow run {run}.")).is_some_and(|at| at < landed));
        let at = at.unwrap_or_else(|| panic!("the clearing comes before the landing: {words}"));
        by_run[at - 2] = Some(change);
    }
    assert!(by_run.iter().all(Option::is_some), "run 2 cleared one landing and run 3 the other: {by_run:?}");
    let mut merges: Vec<u64> = d.pulls().iter().map(|pull| pull.merged.expect("every pull merged")).collect();
    merges.sort_unstable();
    let runs: Vec<_> = d.tier_runs().into_iter().skip(1).map(|run| (run.commit, run.passed)).collect();
    assert_eq!(runs, [(merges[0], Some(true)), (merges[1], Some(true))], "a run at each landing, in turn");
}
