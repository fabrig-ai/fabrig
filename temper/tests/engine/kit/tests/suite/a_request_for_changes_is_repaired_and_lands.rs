//! A review that asks for changes is a repair, not a failure: the repair is told the review's words and the
//! change lands.
//! A port of `reviews.rs`'s `a_request_for_changes_is_still_a_repair`.
//!
//! The port drops the repair and failure counts and the verdict rows of the change: it reads the words the repair was
//! told, and the change landing with the repair's file in main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_request_for_changes_is_repaired_and_lands() {
    let mut d = deploy();
    d.next(Who::Charter("reviewer"), Act::Verdict { pass: false, words: "fix the unsafe edge" });
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("fix.md", "unsafe")]));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("fix.md", "safe")]));
    let change = d.work(&CHANGE, Ask::words("Small fix"));
    d.run_until_quiet();
    let words = b"fix the unsafe edge";
    let told = d.told(Who::Charter("implementer"));
    assert!(
        told.iter().any(|one| one.windows(words.len()).any(|part| part == words)),
        "the repair is told the review's words"
    );
    assert!(d.task(change).hold.is_none(), "a request for changes holds nothing");
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"fix.md").as_deref(), Some(b"safe".as_slice()), "the repair's file is in main");
}
