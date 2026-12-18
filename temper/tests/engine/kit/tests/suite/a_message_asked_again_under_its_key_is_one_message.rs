//! A message whose answer was lost is asked again under its key: the engine answers as it did and the chat's
//! run hears the words once. A port of the client world's `a_kept_message_asked_again_under_its_key_gets_the_
//! first_answer`; the tools' retry of a busy act and their reading of a kept answer are
//! `temper-client-shell-cli`'s `an_act_answered_busy_then_done_prints_within_a_span_of_its_clearing` and
//! `a_jig_rerun_prints_the_kept_requests_success_as_its_own`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const KEY: u8 = 51;
const WORDS: &str = "Next direction";

#[test]
fn a_message_asked_again_under_its_key_is_one_message() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    d.next(Who::Task(chat), Act::Wait);
    let first = d.tell_under_key(chat, KEY, WORDS).expect("the words are taken");
    let heard = |d: &temper_engine_kit::D| {
        d.told(Who::Task(chat)).iter().filter(|text| text.as_ref() == WORDS.as_bytes()).count()
    };
    assert_eq!(heard(&d), 1);
    let again = d.tell_under_key(chat, KEY, WORDS).expect("the same name answers as before");
    assert_eq!(again, first, "the replay is the first answer");
    assert_eq!(heard(&d), 1, "the replay told the run nothing more");
    d.tell_under_key(chat, KEY + 1, WORDS).expect("another key is another message");
    assert_eq!(heard(&d), 2);
}
