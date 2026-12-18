//! A change that does not apply ends done in its producer's words: no hold, nothing for the person, nothing
//! landed.
//! A port of `producer_failure.rs`'s `an_inapplicable_change_finishes_without_a_hold`.
//!
//! The port drops the requester's reply to the conclusion (a chat turn), the notice's message kind, and the
//! change row's having no pull and no merge: a page shows the task done with its words and main untouched.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

const WORDS: &str = "the repository has no search UI: it is a table-printing command-line program; no files changed";

#[test]
fn an_inapplicable_change_ends_done_without_a_hold() {
    let mut d = deploy();
    let tip = d.tip(b"main");
    let change = d.work(&CHANGE, Ask::words("Fix the empty search state"));
    d.next(Who::Task(change), Act::NoChange(WORDS));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(view.result.as_deref(), Some(WORDS.as_bytes()));
    assert_eq!(view.hold, None);
    assert!(d.needs().iter().all(|need| need.task != change), "nothing is asked of the person");
    assert!(d.pulls().is_empty(), "no pull was made");
    assert_eq!(d.tip(b"main"), tip, "main did not move");
    d.close();
}
