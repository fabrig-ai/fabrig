//! A tier whose runner never reports leaves a landing verifying until the project's bound passes; then the change
//! ends, told that main gave no verdict.
//! A port of `tiers.rs`'s `a_silent_runner_past_the_bound_ends_landed_uncleared`.
//!
//! The port drops the change row's state, the panel and the live tier task's words. It keeps what a person sees:
//! the change is not ended before the bound and ends after it with the words of the bound, and the forge's run
//! never ended.
use temper_engine_kit::{Ask, CHANGE, Duration, deploy_silent_tier};

#[test]
fn a_silent_runner_past_the_bound_ends_landed_uncleared() {
    let mut d = deploy_silent_tier(60_000);
    let change = d.work(&CHANGE, Ask::words("Small fix").file("file", "small fix"));
    d.run_until_quiet();
    d.pass(Duration::from_secs(30));
    assert!(d.task(change).result.is_none(), "the change waits for a verdict inside the bound");
    d.pass(Duration::from_secs(90));
    let result = d.task(change).result.expect("the change ended past the bound");
    let words = String::from_utf8_lossy(&result);
    assert!(words.contains("Not cleared: no verdict within the verification bound."), "{words}");
    assert!(d.tier_runs().iter().all(|run| run.passed.is_none()), "no run of the silent tier ended");
}
