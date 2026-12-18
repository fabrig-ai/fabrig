//! A person's words to a change whose producer has ended are refused: the change is no one's to talk to.
//! A port of `party_words.rs`'s `a_change_refuses_party_words_after_its_producer_ends`.
//!
//! The landing is held so that the change is still live once its producer ends. The port drops the producer's
//! `Finished` state and the empty inbox copy: the refusal is what the person sees, and nothing reaches a run.
use temper_engine_kit::{Ask, CHANGE, Who, deploy};

#[test]
fn words_after_the_producer_ends_are_refused() {
    let mut d = deploy();
    d.hold_landings(true);
    let change = d.work(&CHANGE, Ask::words("Small fix"));
    d.run_until_quiet();
    let refused = d.try_tell(change, "Keep the heading.").expect_err("the words are refused");
    assert!(refused.contains("NotOffered"), "the refusal: {refused}");
    let heard = d.told(Who::Charter("implementer"));
    assert!(!heard.iter().any(|words| words.as_ref() == b"Keep the heading."), "no run heard the words");
}
