//! A landing that went red says on its change's page which tests its tier's run found failing, and the forge's
//! verdict on the landing links that run. The changes landed around it are cleared and say nothing of tests.
//! A port of the red panel and the verdict row `tiers.rs`'s `red_range` and
//! `a_red_landing_names_each_part_and_reads_the_rerun_log` read.
//!
//! The port drops the agent's `read_ci` checks text, the job pins of the judged run, the rerun and the probe, and
//! the rerun's log: they are what a triager reads through a tool, and the world keeps them
//! (`a_red_landing_names_each_part_and_reads_the_rerun_log`). It keeps what a person reads: the failing tests the
//! page names, and the run the forge's verdict links, which is the judged run and not its rerun or probe.
use temper_engine_kit::{Ask, CHANGE, FAILING, deploy_tiered};

#[test]
fn a_red_landings_page_names_each_failing_test_and_its_run() {
    let mut d = deploy_tiered();
    let before = d.work(&CHANGE, Ask::words("Document it").file("docs", "only documentation"));
    let red = d.work(&CHANGE, Ask::words("Add tests").file("failures", FAILING));
    let after = d.work(&CHANGE, Ask::words("Edit it").file("file", "unrelated edit"));
    d.run_until_quiet();
    d.play_tier_runs();
    assert_eq!(d.tier_lines(red), ["slow run 2 · owns 2 tests: suite.alpha, suite.beta"]);
    assert_eq!(d.tier_lines(before), Vec::<String>::new(), "a cleared change names no tests");
    assert_eq!(d.tier_lines(after), Vec::<String>::new(), "a cleared change names no tests");
    let judged = d.tier_runs().into_iter().find(|run| run.passed == Some(false) && run.only.is_none());
    let judged = judged.expect("the run that judged the range failed");
    let tip = d.pulls().iter().filter_map(|pull| pull.merged).max().expect("the landings merged");
    let verdict = d.statuses_at(tip).into_iter().find(|status| status.context.as_ref() == b"temper/verdict/slow");
    let verdict = verdict.expect("the forge shows the tier's verdict at the tip");
    assert_eq!(verdict.description.as_ref(), b"run 2 failed: 2 blamed, 0 inherited");
    let link = String::from_utf8_lossy(&verdict.link).into_owned();
    assert!(link.ends_with(&format!("/runs/{}", judged.number)), "the verdict links the judged run: {link}");
}
