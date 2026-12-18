//! A person's words to a change in work reach its running producer, once.
//! A port of `party_words.rs`'s `party_words_reach_the_active_producer_as_person_words`.
//!
//! The port drops the inbox copy's sender, kind and message number (the producer's brief and messages show
//! the words, not its inbox row) and the change's own unchanged inbox. The held producer's words stay unread
//! in its inbox until it reads them, which no page shows: `party_words_reach_a_producer_held_while_active`
//! stays where the inbox is read.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

const WORDS: &str = "Keep the café heading.\nLeave its examples unchanged.";

#[test]
fn a_persons_words_reach_the_changes_running_producer() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Small fix"));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let heard = |d: &temper_engine_kit::D| {
        d.told(Who::Charter("implementer")).iter().filter(|words| words.as_ref() == WORDS.as_bytes()).count()
    };
    assert_eq!(heard(&d), 0, "nothing was said yet");
    d.tell(change, WORDS);
    d.run_until_quiet();
    assert_eq!(heard(&d), 1, "the running producer was handed the words once");
}
