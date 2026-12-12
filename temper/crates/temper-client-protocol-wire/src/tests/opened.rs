//! Retained offer and opening answers, but no request for a separate opening.
use crate::v1 as w;
use crate::v1::Record;

// v47, tag 24, project 1, no repository, docs/x, no at or into, title Fix,
// no body, as-allowed budget; from the retired request layout.
const RETIRED_OPEN: &[u8] = b"\x00\x2f\x18\x00\x00\x00\x01\0\x00\x00\x00\x06docs/x\0\0\x00\x00\x00\x03Fix\0\x01";

#[test]
fn retired_opening_request_is_not_a_current_request() {
    assert!(crate::decode_requesting(RETIRED_OPEN, &w::CEILINGS).is_none());
    let reserved = w::Requesting { request: w::Request::Reserved24 };
    assert!(crate::decode_requesting(&crate::requesting(&reserved), &w::CEILINGS).is_none());
    let checkpoint = w::Requesting { request: w::Request::Checkpoint };
    assert_eq!(crate::decode_requesting(&crate::requesting(&checkpoint), &w::CEILINGS), Some(checkpoint));
}

#[test]
fn the_previous_layout_keeps_accepts_but_refuses_the_retired_act() {
    use skein_codec::{
        layout::{Misconverted, Mode, Plan, Refused, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    const PREVIOUS_REQUEST_HEAD: &str = "record OpenChange { project: u32 repository: option DraftRepository branch: bytes 1024 at: option bytes 64 into: option bytes 1024 title: bytes 256 body: option bytes 16384 budget: OpenBudget }\nenum Request {";
    let previous = crate::CLIENT_SCHEMA.replacen("enum Request {", PREVIOUS_REQUEST_HEAD, 1).replacen(
        ", reserved_24, checkpoint, start_work: StartWork",
        ", open_change: OpenChange, checkpoint, start_work: StartWork",
        1,
    );
    let previous = schema::parse(previous.as_bytes()).expect("previous request layout");
    let current = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).expect("current request layout");
    let old = previous.root(b"Requesting", None).unwrap();
    let new = current.root(b"Requesting", None).unwrap();
    let read = Plan::between(Mode::Read, &previous, old, &[], &current, new, &[]).unwrap();
    let write = Plan::between(Mode::Read, &current, new, &[], &previous, old, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&read));
    let mut out = Buffer::with_capacity(128);
    let Err(Misconverted::Refused(index)) = read.convert(RETIRED_OPEN, &mut out, &mut work) else {
        panic!("the removed request is not translated into another act")
    };
    assert_eq!(read.refusal(index), Some((Refused::Variant, "Request", "open_change")));

    let accept = w::Requesting {
        request: w::Request::AcceptOffer(w::AcceptOffer {
            project: 1,
            task: 6,
            offer: 2,
            budget: w::OpenBudget::AsAllowed,
        }),
    };
    let mut older = Buffer::with_capacity(128);
    assert!(work.fit(&write));
    write.convert(&crate::requesting(&accept), &mut older, &mut work).unwrap();
    assert_eq!(older.as_slice(), crate::requesting(&accept).as_ref(), "the keyed request digest stays the same");
    let mut newer = Buffer::with_capacity(128);
    assert!(work.fit(&read));
    read.convert(older.as_slice(), &mut newer, &mut work).unwrap();
    assert_eq!(crate::decode_requesting(newer.as_slice(), &w::CEILINGS), Some(accept));
}

#[test]
fn accept_offer_uses_its_current_tag_and_keeps_both_budgets_and_typed_answers() {
    for budget in [w::OpenBudget::Amount(w::OpenAmount { amount: 500 }), w::OpenBudget::AsAllowed] {
        let request = w::Requesting {
            request: w::Request::AcceptOffer(w::AcceptOffer { project: 1, task: u64::MAX, offer: u32::MAX, budget }),
        };
        let bytes = crate::requesting(&request);
        assert_eq!(request.request.encode(&w::CEILINGS).unwrap().first(), Some(&28), "AcceptOffer follows MoveWork");
        assert_eq!(crate::decode_requesting(&bytes, &w::CEILINGS), Some(request));
    }
    for outcome in [
        w::Outcome::OfferLanding(w::OfferLanding { task: 7 }),
        w::Outcome::LandRefused(w::LandRefused {
            task: 6,
            offer: 2,
            reason: w::LandRefusal::Landing(w::OfferWork { task: 7 }),
        }),
        w::Outcome::LandRefused(w::LandRefused { task: 6, offer: 2, reason: w::LandRefusal::NotLanded }),
        w::Outcome::LandRefused(w::LandRefused {
            task: 6,
            offer: 2,
            reason: w::LandRefusal::Busy(w::CopyBusy { change: 7 }),
        }),
        w::Outcome::LandRefused(w::LandRefused {
            task: 6,
            offer: 2,
            reason: w::LandRefusal::WayNotExit(w::WayNotExit {
                way: b"land".as_slice().into(),
                exits: skein_lib::List::from_boxed(Box::new([b"ship".as_slice().into()])),
                again: Some(3),
            }),
        }),
        w::Outcome::LandRefused(w::LandRefused {
            task: 6,
            offer: 2,
            reason: w::LandRefusal::RecipeChanged(w::RecipeChanged {
                way: b"land".as_slice().into(),
                offered_revision: 12,
                current_revision: 14,
                again: None,
            }),
        }),
    ] {
        let answer = w::Answer { outcome };
        let encoded = answer.encode(&w::CEILINGS).unwrap();
        let mut reader = skein_lib::Reader::new(&encoded);
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut reader), Ok(answer));
        assert!(reader.is_empty());
    }
}
