//! What one answer or release sends and keeps: its words whole, once, and its line after the inbox is read again.
use super::{
    CHOICE, FIRST, HOLD_DUE, Pages, answer_fixtures, chats, choose, done, expected, fire, fixture, inbox_address,
    lines, open, outcome, reply_to, sent, went,
};
use crate::{pages::Act, tests::fixtures};
use jig_client::contract as c;
use skein_lib::List;
use temper_client_protocol_wire::CUE_BYTES;

fn padded(start: &str) -> Box<[u8]> {
    let mut words = List::with_capacity(CUE_BYTES);
    for byte in start.as_bytes() {
        words.push(*byte).unwrap();
    }
    for _ in start.len()..usize::try_from(CUE_BYTES).unwrap() {
        words.push(b'a').unwrap();
    }
    words.into_boxed()
}

#[test]
fn a_reply_keeps_its_lines_and_utf8_words_whole_up_to_the_bound() {
    for start in ["Oui — café.\nKeep the fallback: yes.\n", "Café <&>?\n\nTwo\r\nlines", "日本語\n"] {
        for (mut pages, object) in answer_fixtures() {
            let words = padded(start);
            assert_eq!(words.len(), usize::try_from(CUE_BYTES).unwrap());
            assert!(reply_to(&mut pages, object, &words).is_empty());
            went(&mut pages, chats());
            let ask = sent(&mut fire(&mut pages, HOLD_DUE)).1;
            assert_eq!(ask, expected(object, &words, fixtures::PROJECT), "{start:?} is sent whole");
        }
    }
}

#[test]
fn pressing_twice_holds_one_answer_and_sends_it_once() {
    for (mut pages, object) in answer_fixtures() {
        assert!(choose(&mut pages, 0, object).is_empty());
        assert!(choose(&mut pages, 10, object).is_empty());
        assert_eq!(lines(&pages).len(), 1, "one answered line for two presses");
        assert!(fire(&mut pages, HOLD_DUE - 1).is_empty(), "nothing is sent before the hold ends");
        let mut out = fire(&mut pages, HOLD_DUE);
        assert_eq!(sent(&mut out).1, expected(object, CHOICE, fixtures::PROJECT));
        assert!(fire(&mut pages, HOLD_DUE * 2).is_empty(), "it is sent once");
    }
}

#[test]
fn a_lost_confirmation_reopens_the_card_and_the_same_words_send_again() {
    let mut pages: Box<Pages> = Box::new(fixture());
    choose(&mut pages, 0, FIRST);
    let (first, ask) = sent(&mut fire(&mut pages, HOLD_DUE));
    outcome(&mut pages, first, jig_client::Outcome::Lost);
    assert!(open(&pages).contains(&FIRST), "the card is open again");
    choose(&mut pages, HOLD_DUE, FIRST);
    let (second, again) = sent(&mut fire(&mut pages, HOLD_DUE * 2));
    assert_eq!(again, ask, "the same answer goes again");
    assert_ne!(first, second, "as a new request");
}

#[test]
fn reading_the_inbox_again_drops_the_answered_question_and_keeps_its_line() {
    let mut pages = fixture();
    choose(&mut pages, 0, FIRST);
    let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
    outcome(&mut pages, key, done());
    went(&mut pages, chats());
    assert!(pages.inbox().is_none(), "leaving the inbox drops what it read");
    went(&mut pages, inbox_address());
    assert_eq!(open(&pages).as_ref(), [], "the answered question is not open again");
    assert_eq!(lines(&pages).len(), 1, "the session keeps the line of what it answered");
    assert!(pages.needs().refused(FIRST).is_none());
}

#[test]
fn releasing_an_inbox_hold_waits_for_confirmation_then_sends_the_revision_the_card_showed() {
    let acts = fixtures::acts::decide;
    let object = c::ObjectKey::Escalation(fixtures::acts::TASK);
    let mut pages = fixtures::acts::pages(object, fixtures::acts::held(c::ActKind::Release));
    let mut out = fixtures::acts::act(&mut pages, acts(object, c::ActKind::Release));
    assert!(fixtures::acts::sent(&mut out).is_empty(), "releasing waits for confirmation");
    assert!(pages.confirmation().is_some());
    let mut out = fixtures::acts::act(&mut pages, Act::Confirm);
    assert_eq!(
        fixtures::acts::sent(&mut out).as_ref(),
        [c::Ask::Release {
            project: fixtures::PROJECT,
            task: fixtures::acts::TASK,
            revision: fixtures::acts::REVISION,
            again: None
        }]
    );
    assert!(fixtures::acts::sent(&mut fixtures::acts::act(&mut pages, Act::Confirm)).is_empty(), "it is sent once");
}
