//! A task waiting for a verdict starts when the verdict is a no; the task after it is held when that one fails.
//!
//! A port of `root_routes.rs`'s `a_negative_verdict_starts_dependents_and_a_failure_holds_them`: the original
//! keeps the verdict the second task's brief carries.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHECKED, CallAnswer, Who, deploy};

#[test]
fn a_negative_verdict_starts_dependents_and_a_failure_holds_them() {
    let mut d = deploy();
    d.add_directing_ways();
    let owner = d.work(&CHECKED, Ask::words("Own the work"));
    d.next(Who::Task(owner), Act::Wait);
    d.run_until_quiet();
    let call = d.delegates_in_order(owner, &[("check", "Check"), ("respond", "Respond"), ("respond", "Finish")]);
    d.next(Who::Task(owner), Act::Verdict { pass: false, words: "No" });
    d.next(Who::Task(owner), Act::Fail("Blocked"));
    let answer = d.call_from(owner, call);
    assert!(matches!(answer, CallAnswer::Delegated(_)), "{answer:?}");
    d.run_until_quiet();
    let [check, respond, finish] = d.children(owner)[..] else { panic!("three tasks") };
    assert!(d.task(check).done, "the check ended with its no");
    assert!(matches!(d.task(respond).phase, PhaseLine::Ended) && !d.task(respond).done, "the response failed");
    assert!(matches!(d.task(finish).phase, PhaseLine::Held { .. }), "the last is held by it");
}
