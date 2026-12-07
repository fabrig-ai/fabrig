//! Card shapes and retained call replies (temper/docs/design/domain/copies/following.md, 8).
use crate::fixture;
use skein_codec::{
    Record,
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, List, Wall, bytes};
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};
use temper_protocol_store::{self as store, records, v25};

fn reach() -> Reach {
    Reach {
        kind: Kind::Dependency,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        words: None,
        dial: Dial::AsSet,
    }
}

fn convert(plan: &Plan, input: &[u8]) -> Box<[u8]> {
    let mut work = Workspace::new();
    let mut out = Buffer::with_capacity(4096);
    assert!(work.fit(plan));
    plan.convert(input, &mut out, &mut work).expect("value converts between layouts");
    out.as_slice().into()
}

#[test]
fn a_decided_row_from_before_cards_drops_the_suggestion_but_keeps_its_question_link() {
    let row = forge::Stored::Decided(forge::Decided {
        project: 1,
        number: 2,
        party: 3,
        task: 4,
        at: Wall::from_nanos(5),
        question: b"Which dependency?".as_slice().into(),
        options: Box::default(),
        took: None,
        why: Box::default(),
        overturned: false,
        reach: reach(),
        answered: Some(forge::DecisionAnswer { asker: 6, question: 7, head: Some(Box::from([b'a'; 64])) }),
        goal: None,
    });
    let text = store::OWNER_SET.families.first().expect("store family").current;
    let prior = text.replace("dropped suggestion:", "suggestion:");
    let old = schema::parse(prior.as_bytes()).expect("previous row layout");
    let new = schema::parse(text.as_bytes()).expect("current row layout");
    let old_row = old.root(b"Row", Some(b"decided")).expect("previous decided root");
    let new_row = new.root(b"Row", Some(b"decided")).expect("current decided root");
    let write = Plan::between(Mode::Read, &new, new_row, &[], &old, old_row, &[]).expect("previous layout plan");
    let read = Plan::between(Mode::Read, &old, old_row, &[], &new, new_row, &[]).expect("current layout plan");
    let prior = convert(&write, &records::encode(&row));
    let no_suggestion = prior.strip_suffix(&[0]).expect("a current ask writes none to the previous field");
    let suggestion = v25::Suggestion {
        options: List::from_boxed(Box::new([Box::from(b"Keep".as_slice()), Box::from(b"Replace".as_slice())])),
        took: 1,
        why: b"A simpler fit".as_slice().into(),
    };
    let suggestion = suggestion.encode(&v25::CEILINGS).expect("previous suggestion");
    let before = bytes::concat(&[no_suggestion, &[1], &suggestion]);
    let after = convert(&read, &before);
    assert_eq!(after, records::encode(&row));
    let bounds = store::bounds(&fixture::LIMITS, fixture::LIMITS.client.op_bytes).expect("fixture bounds");
    let key = store::keys::encode(&forge::stored_key(&row), u32::MAX).expect("decision key");
    assert_eq!(records::row(&key, &after, &bounds), Ok(row));
}

fn call(feedback: forge::DecidedFeedback) -> forge::Stored {
    forge::Stored::Call {
        key: forge::NamedCall { task: 1, attempt: 2, completion: 3, position: 4 },
        answer: forge::CallPayload::Decided { took: None, reach: Some(reach()), feedback: Some(feedback) },
    }
}

#[test]
fn a_retained_suggested_call_is_read_with_its_words() {
    let value = call(forge::DecidedFeedback::Suggested { question: 7, choice: b"Replace".as_slice().into() });
    let text = store::OWNER_SET.families.first().expect("store family").current;
    let prior = text.replace(", carded: DecidedCarded, uncarded: DecidedUncarded", "");
    let old = schema::parse(prior.as_bytes()).expect("previous call layout");
    let new = schema::parse(text.as_bytes()).expect("current call layout");
    let old_root = old.root(b"Row", Some(b"call")).expect("previous call root");
    let new_root = new.root(b"Row", Some(b"call")).expect("current call root");
    let write = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).expect("previous layout plan");
    let read = Plan::between(Mode::Read, &old, old_root, &[], &new, new_root, &[]).expect("current layout plan");
    let before = convert(&write, &records::encode(&value));
    let after = convert(&read, &before);
    let bounds = store::bounds(&fixture::LIMITS, fixture::LIMITS.client.op_bytes).expect("fixture bounds");
    assert_eq!(records::decode(&after, &bounds), Ok(value));
}

#[test]
fn card_feedback_keeps_the_card_task_and_each_refusal() {
    use forge::{CardWhy, DecidedFeedback};
    let bounds = store::bounds(&fixture::LIMITS, fixture::LIMITS.client.op_bytes).expect("fixture bounds");
    let carded = call(DecidedFeedback::Carded { question: 7, task: 8 });
    assert_eq!(records::decode(&records::encode(&carded), &bounds), Ok(carded));
    // Pin which refusal is kept for each tag, including linked with no destination task.
    for (why, tag) in [
        (CardWhy::NoPerson, 0),
        (CardWhy::Closing, 1),
        (CardWhy::Held, 2),
        (CardWhy::NotOpen, 3),
        (CardWhy::NotHeld, 4),
        (CardWhy::Linked, 5),
        (CardWhy::Room, 6),
    ] {
        let uncarded = call(DecidedFeedback::Uncarded { question: 7, why });
        let bytes = records::encode(&uncarded);
        assert_eq!(bytes.last(), Some(&tag));
        assert_eq!(records::decode(&bytes, &bounds), Ok(uncarded));
    }
}

#[test]
fn a_chat_card_round_trips_under_its_chat_and_card_key() {
    let card = forge::ChatCard { chat: 10, card: 11, asker: 12, question: 13, reach: reach() };
    let row = forge::Stored::ChatCard(card);
    let key = forge::Key::ChatCard { chat: 10, card: 11 };
    assert_eq!(forge::stored_key(&row), key);
    let bounds = store::bounds(&fixture::LIMITS, fixture::LIMITS.client.op_bytes).expect("fixture bounds");
    let key = store::keys::encode(&key, u32::MAX).expect("chat card key");
    let bytes = records::encode(&row);
    assert_eq!(records::row(&key, &bytes, &bounds), Ok(row));
    let wrong = store::keys::encode(&forge::Key::ChatCard { chat: 11, card: 10 }, u32::MAX).expect("different key");
    assert_eq!(records::row(&wrong, &bytes, &bounds), Err(store::Undecodable::Malformed));
}
