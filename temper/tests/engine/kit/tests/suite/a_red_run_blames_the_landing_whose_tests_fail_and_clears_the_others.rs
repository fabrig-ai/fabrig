//! Three changes land while main is judged: one adds failing tests. The run that covers them fails, a probe of
//! the landing that changed the tests names the blame, and the other landings are cleared. The blamed change stays
//! unended.
//! A port of `tiers.rs`'s `a_red_range_reruns_and_skips_the_unchanged_landing`.
//!
//! The port starts the changes as changes, not through a chat's tool. It drops the dispatch branches and inputs,
//! the tier task's words and the red panel's text: a person sees the changes' pages and the forge's runs. It keeps
//! the story: the unrelated landings are cleared by the second run, the blamed one is not, and the forge ran the
//! range, its confirming rerun of the failing tests and one probe of the landing that owns them.
use temper_engine_kit::{Ask, CHANGE, FAILING, deploy_tiered};

#[test]
fn a_red_run_blames_the_landing_whose_tests_fail_and_clears_the_others() {
    let mut d = deploy_tiered();
    let docs = d.work(&CHANGE, Ask::words("Document it").file("docs", "only documentation"));
    let red = d.work(&CHANGE, Ask::words("Add tests").file("failures", FAILING));
    let other = d.work(&CHANGE, Ask::words("Edit it").file("file", "unrelated edit"));
    d.run_until_quiet();
    d.play_tier_runs();
    for change in [docs, other] {
        let result = d.task(change).result.expect("a cleared change has its result");
        assert!(String::from_utf8_lossy(&result).contains("Cleared by slow run 2."), "{change} is cleared by run 2");
    }
    let blamed = d.task(red);
    assert_eq!((blamed.done, blamed.result), (false, None), "the red change is not cleared");
    let merges: Vec<u64> = d.pulls().iter().map(|pull| pull.merged.expect("every pull merged")).collect();
    let [_, red_merge, other_merge] = merges[..] else { panic!("three pulls: {merges:?}") };
    let runs: Vec<_> = d.tier_runs().into_iter().skip(1).map(|run| (run.commit, run.passed, run.only)).collect();
    let failing = Some(FAILING.to_owned());
    assert_eq!(
        runs,
        [
            (other_merge, Some(false), None),
            (other_merge, Some(false), failing.clone()),
            (red_merge, Some(false), failing),
        ],
        "the range, its rerun of the failing tests, then the landing that owns them alone; the documentation skipped"
    );
}
