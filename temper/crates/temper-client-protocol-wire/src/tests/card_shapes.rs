//! The card members and suggestion tombstones (domain/copies/following.md, 8).
use crate::{CLIENT_SCHEMA, v1 as w};
use alloc::boxed::Box;
use skein_codec::{
    Record,
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, List, Reader, bytes};

fn reach() -> w::Reach {
    w::Reach {
        kind: w::ReachKind::Dependency,
        class: w::ReachClass::Ask,
        reason: w::ReachReason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: w::ReachDial::AsSet,
        words: Box::default(),
    }
}

fn through_previous(root: &[u8], current: &[u8], suggestion: &[u8]) -> Box<[u8]> {
    let prior = CLIENT_SCHEMA.replace("dropped suggestion:", "suggestion:");
    let (before, question) = prior.split_once("record CopyWorkQuestion {").expect("copy work question");
    let (_, after) = question.split_once('}').expect("end of the work question record");
    let prior = bytes::concat(&[
        before.as_bytes(),
        b"record CopyWorkQuestion { task: u64 number: u64 suggestion: option CopyWorkSuggestion = none }",
        after.as_bytes(),
    ]);
    let old = schema::parse(&prior).expect("previous client schema");
    let new = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current client schema");
    let old_root = old.root(root, None).expect("previous root");
    let new_root = new.root(root, None).expect("current root");
    let write = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).expect("write to previous client");
    let read = Plan::between(Mode::Read, &old, old_root, &[], &new, new_root, &[]).expect("read from previous engine");
    let mut work = Workspace::new();
    let mut previous = Buffer::with_capacity(4096);
    assert!(work.fit(&write));
    write.convert(current, &mut previous, &mut work).expect("downgrade record");
    // The target has the field, but an older client reads it as none from this build.
    let base = previous.as_slice().strip_suffix(&[0]).expect("no suggestion in downward conversion");
    let old_with_choice = bytes::concat(&[base, &[1], suggestion]);
    let mut now = Buffer::with_capacity(4096);
    assert!(work.fit(&read));
    read.convert(&old_with_choice, &mut now, &mut work).expect("read a real suggestion from the previous engine");
    now.as_slice().into()
}

#[test]
fn a_previous_asked_row_loses_only_its_suggestion() {
    let asked = w::Asked {
        number: 7,
        task: 3,
        at: 9,
        reach: reach(),
        answered: Some(w::Answered { asker: 4, question: 12, head: None }),
    };
    let suggestion = w::Suggestion {
        options: List::from_boxed(Box::new([Box::from(b"Keep".as_slice()), Box::from(b"Replace".as_slice())])),
        took: 1,
        why: b"A simpler fit".as_slice().into(),
    };
    let encoded = asked.encode(&w::CEILINGS).expect("current ask");
    let suggestion = suggestion.encode(&w::CEILINGS).expect("previous suggestion");
    let read = through_previous(b"Asked", &encoded, &suggestion);
    assert_eq!(read, encoded);
}

#[test]
fn a_copy_question_keeps_its_card_and_reads_a_previous_suggestion_as_no_card() {
    let question = w::CopyWorkQuestion { task: 4, number: 12, card: Some(23) };
    let encoded = question.encode(&w::CEILINGS).expect("card on a copy question");
    assert_eq!(w::CopyWorkQuestion::decode(&w::CEILINGS, &mut Reader::new(&encoded)).as_ref(), Ok(&question));
    let suggestion =
        w::CopyWorkSuggestion { took: b"Replace".as_slice().into(), why: b"A simpler fit".as_slice().into() };
    let suggestion = suggestion.encode(&w::CEILINGS).expect("previous suggestion");
    let read = through_previous(b"CopyWorkQuestion", &encoded, &suggestion);
    assert_eq!(
        w::CopyWorkQuestion::decode(&w::CEILINGS, &mut Reader::new(&read)),
        Ok(w::CopyWorkQuestion { card: None, ..question })
    );
}

#[test]
fn a_need_part_keeps_its_card_and_defaults_it_only_at_the_previous_tail() {
    let mut part = w::NeedPart {
        requester: None,
        milestone: None,
        goal: None,
        path: List::from_boxed(Box::new([w::NeedNode { task: 3, kind: w::NeedNodeKind::Chat }])),
        card: Some(w::NeedCard { asker: 4, question: 12, reach: reach() }),
    };
    let current = part.encode(&w::CEILINGS).expect("need part with a card");
    assert_eq!(crate::decode_need_part(&current, &w::CEILINGS).as_ref(), Some(&part));
    let short = &current[..current.len() - 1];
    assert_eq!(crate::decode_need_part(short, &w::CEILINGS), None, "a truncated card is not an absent field");
    part.card = None;
    let none = part.encode(&w::CEILINGS).expect("need part with no card");
    let old = none.strip_suffix(&[0]).expect("one new none marker");
    assert_eq!(crate::decode_need_part(old, &w::CEILINGS), Some(part));
}
