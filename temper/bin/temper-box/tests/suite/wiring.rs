//! The short path through main on fakes (temper/docs/design/testing/process-tier.md).
use crate::support;

#[test]
fn a_scratch_binary_answers_one_chat_and_drains() {
    let scratch = support::Scratch::new("main-wiring");
    support::lay_configuration(scratch.path(), &support::Forge::Unreached);
    support::stock_agent(scratch.path());
    // Ask temper needs no home repository; this wiring story reaches no forge.
    let seen = support::run_ask(scratch.path(), b"Hello", support::ANSWER, support::WITHIN);
    assert_eq!((seen.signed_in, seen.finished), (1, true));
    let journal = String::from_utf8_lossy(&seen.stderr);
    assert!(journal.lines().any(|line| line.starts_with("run ") && line.ends_with(": unconfined")), "{journal}");
    scratch.remove();
}
