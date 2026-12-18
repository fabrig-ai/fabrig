//! A change that has landed in main is not done until a run of the project's after-landing tier has cleared it.
//! A port of `tiers.rs`'s `a_chats_change_waits_for_main_to_clear_it`.
//!
//! The port starts the change as a change, not through a chat's tool, and lands it by queue only: the landing by
//! turn keeps its own test. It drops the tier task's words ("green, cleared 1 landing"), the panel's steps and the
//! tier row's sequence: a person sees the change's page, the pull and the forge's runs. It keeps the story: the
//! file is in main, the change is still not ended while its landing is verified, and ends done once a run that
//! covers the landing's merge passes.
use temper_engine_kit::{Ask, CHANGE, deploy_tiered};

#[test]
fn a_landed_change_waits_for_main_to_clear_it() {
    let mut d = deploy_tiered();
    let change = d.work(&CHANGE, Ask::words("Small fix").file("file", "small fix"));
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"small fix".as_slice()), "its file is in main");
    let view = d.task(change);
    assert_eq!((view.done, view.result), (false, None), "landed, the change is still verifying");
    d.play_tier_runs();
    assert!(d.task(change).done, "the change ended done once main cleared it");
    let merged = d.pulls()[0].merged.expect("the pull merged");
    let run = d.tier_runs().into_iter().find(|run| run.commit == merged).expect("a run judged the landing");
    assert_eq!(run.passed, Some(true), "the run that cleared it passed");
}
