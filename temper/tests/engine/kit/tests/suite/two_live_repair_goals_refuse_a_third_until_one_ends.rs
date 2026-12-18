//! The project's triager may have two repair goals live; a third is refused in words naming them until one ends.
//! A port of `red_findings/repairs.rs`'s `two_live_repair_goals_refuse_a_third_until_one_ends`.
//!
//! The port drops the rows the refusal leaves untouched, the decided rows of the routine-repairs dial and the
//! order of the refusals, which the step tests of `temper-engine-domain-forge` keep. It keeps the story: three
//! reds are the triager's findings, its first two repairs are live goals, the third is refused naming them, and
//! once one is cancelled the third is made.
use temper_engine_kit::{Act, Holder, Who, deploy_triaged};

#[test]
fn two_live_repair_goals_refuse_a_third_until_one_ends() {
    let mut d = deploy_triaged();
    // Each landing adds a failing test, so each red is a finding of its own.
    for failing in ["suite.alpha\n", "suite.alpha\nsuite.beta\n", "suite.alpha\nsuite.beta\nsuite.gamma\n"] {
        d.push(b"main", "failures", failing);
        d.run_until_quiet();
        d.play_tier_runs();
    }
    let findings = d.findings();
    assert_eq!(findings.len(), 3, "three findings: {findings:?}");
    let Holder::Task(triager) = findings[0].owner else { panic!("the triager holds them: {findings:?}") };
    // The repairs wait at their landing, so their goals stay live.
    d.hold_landings(true);
    for finding in [&["1"], &["2"], &["3"]] {
        d.next(Who::Charter("triager"), Act::TryRepair(finding));
        d.tell(triager, "Repair a finding.");
        d.run_until_quiet();
    }
    let named = d.repairs_named().to_vec();
    let [Ok(first), Ok(second), Err(refusal)] = named.as_slice() else {
        panic!("two goals, then a refusal: {named:?}")
    };
    assert_eq!(refusal, &format!("project 1 has its 2 repairs live: task {first}, task {second}"));
    d.cancel(*first);
    d.run_until_quiet();
    d.next(Who::Charter("triager"), Act::TryRepair(&["3"]));
    d.tell(triager, "Repair the third finding.");
    d.run_until_quiet();
    let named = d.repairs_named();
    assert!(
        matches!(named, [_, _, _, Ok(third)] if ![first, second].contains(&third)),
        "a third goal once one ended: {named:?}"
    );
}
