//! A project that ends a change at its landing does not hold the change for a run of its after-landing tier: the
//! change is done once its pull is merged into main, its result says where it ended, and its branch is gone. Main's
//! tier judges the landing later.
//! Carries the world's `a_queued_change_ends_at_landing_before_the_tier_runs`; the words of the result are the
//! forge vocabulary's `a_landed_changes_result_says_where_it_ended_and_what_cleared_it`, and that the project
//! files no verification and the tier judges nothing is the forge's
//! `a_project_ending_at_landing_makes_no_verification_and_finishes_in_its_merge_step`. The world's by-turn variant
//! (`a_change_by_turn_ends_at_landing_before_the_tier_runs`) is the same story through a goal's turn.
use temper_engine_kit::{Ask, CHANGE, deploy_ending_at_landing};

#[test]
fn a_change_ends_at_its_landing_where_its_project_leaves_the_judging_to_after_landing() {
    let mut d = deploy_ending_at_landing();
    let change = d.work(&CHANGE, Ask::words("Small fix").file("file", "small fix"));
    d.run_until("the change ended at its landing", |d| d.task(change).done);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"small fix".as_slice()), "its file is in main");
    let result = d.task(change).result.expect("the change has its result");
    let words = String::from_utf8_lossy(&result);
    let pulls = d.pulls();
    let [pull] = &pulls[..] else { panic!("one pull") };
    assert!(pull.merged.is_some(), "its pull merged");
    assert!(words.contains("Ended at landing; after landing judges it later."), "{words}");
    assert!(!words.contains("Cleared by"), "no run cleared it: {words}");
    let branch = d.branch_of(change).expect("the change's branch");
    assert_eq!(d.file(&branch, b"file"), None, "its branch is deleted as the change closes");
    assert!(d.tier_runs().iter().all(|run| run.passed.is_none()), "no run of the tier had ended");
}
