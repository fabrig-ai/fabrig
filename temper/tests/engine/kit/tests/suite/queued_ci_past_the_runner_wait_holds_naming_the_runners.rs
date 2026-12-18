//! A change whose CI stays queued for a runner is not held at the stall, then holds once it has waited past the
//! runner bound, in words that name the runners.
//!
//! A port of `stall_hold.rs`'s `queued_ci_past_runner_wait_holds_with_runner_words_and_passes_its_turn` and the
//! queued half of `queued_ci_keeps_its_turn_then_running_ci_stalls_from_its_first_reading`. The port drops the
//! goal's queue (the turn the change passes on), the document's wait bound and the running half (a step test,
//! `checking_waiting_for_a_runner_has_its_own_bound`): it reads the hold as the change's page shows it. The runner
//! bound is set to forty minutes (the stock one is four hours), so that the story passes it in fake time without
//! a long wait.
use temper_engine_kit::{Ask, CHANGE, Duration, deploy_with};

#[test]
fn queued_ci_past_the_runner_wait_holds_naming_the_runners() {
    let mut d = deploy_with(|limits| {
        limits.stall = Some(Duration::from_secs(30 * 60));
        limits.runner_wait = Some(Duration::from_secs(40 * 60));
    });
    let stall = d.world().env.limits.forge.change_policy.stall;
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_queued(change);
    d.run_until_quiet();
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    assert_eq!(d.task(change).hold, None, "queued CI keeps its turn past the stall");
    d.pass(Duration::from_secs(14 * 60));
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("waiting for a runner for CI"), "the hold names the runner wait: {words}");
    assert!(words.contains("build: waiting for a runner"), "the hold names the queued job: {words}");
}
