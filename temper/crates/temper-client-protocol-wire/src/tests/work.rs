//! New way records and the layouts that don't send them (temper/docs/design/domain/ways/README.md, 11).
use crate::{CLIENT_SCHEMA, v1 as w};
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, List, Reader};
use w::Record;

#[test]
fn work_wire_round_trips_without_moving_existing_tags() {
    let limits = &w::CEILINGS;
    for request in [
        w::Request::StartWork(w::StartWork {
            project: 3,
            command: w::Command::Goal,
            way: None,
            words: b"Fix the docs".as_slice().into(),
            repository: None,
            milestone: Some(18),
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: Some(40) })),
            deadline: Some(w::WorkDeadline::Named),
            priority: Some(2),
            llm: Some(w::WorkLlm { model: Some(b"sample-model".as_slice().into()), effort: None, speed: None }),
            ci: Some(false),
            up_to_date: Some(true),
            approvals: Some(List::from_boxed(Box::new([]))),
        }),
        w::Request::MoveWork(w::MoveWork { task: 21 }),
    ] {
        let record = w::Requesting { request };
        let encoded = record.encode(limits).unwrap();
        assert_eq!(crate::decode_requesting(&encoded, limits), Some(record));
    }
    let reading = w::Reading { read: w::Read::Ways(w::WaysRead { project: 3 }) };
    assert_eq!(crate::decode_reading(&reading.encode(limits).unwrap(), limits), Some(reading));
    for state in [
        w::WaysState::Own(w::OwnWays { revision: 7, source: b"acme/shop at 123456789abc".as_slice().into() }),
        w::WaysState::Stock,
        w::WaysState::Unread,
    ] {
        let record = w::Ways {
            offered: List::from_boxed(Box::new([w::OfferedWay {
                name: b"give".as_slice().into(),
                command: Some(w::Command::Change),
                headline: b"Give it".as_slice().into(),
                line: Some(b"Plan and hand it over.".as_slice().into()),
                default: true,
            }])),
            state,
            refused: Some(b"ways.toml:2: a fault".as_slice().into()),
        };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::Ways::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }
    for outcome in [
        w::Outcome::Started(w::Started {
            task: 21,
            way: b"careful".as_slice().into(),
            source: b"acme/shop at 123456789abc".as_slice().into(),
            ignored: List::from_boxed(Box::new([b"--model sample-model".as_slice().into()])),
        }),
        w::Outcome::Unread,
        w::Outcome::WorkRefused(w::WorkRefused { words: b"This way is not offered.".as_slice().into() }),
        w::Outcome::WorkMoved(w::WorkMoved { revision: 9 }),
    ] {
        let record = w::Answer { outcome };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::Answer::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }

    let previous = CLIENT_SCHEMA
        .replace(", start_work: StartWork, move_work: MoveWork", "")
        .replace(", ways: WaysRead", "")
        .replace(", started: Started, work_refused: WorkRefused, unread, work_moved: WorkMoved", "");
    let old = schema::parse(previous.as_bytes()).expect("previous request, read and answer choices");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    for (name, record) in [
        (b"Requesting".as_slice(), w::Requesting { request: w::Request::Checkpoint }.encode(limits).unwrap()),
        (
            b"Reading".as_slice(),
            w::Reading { read: w::Read::LimitHolds(w::LimitHoldsRead { after: Some(3) }) }.encode(limits).unwrap(),
        ),
        (
            b"Answer".as_slice(),
            w::Answer { outcome: w::Outcome::Opened(w::Opened { task: 21 }) }.encode(limits).unwrap(),
        ),
    ] {
        let read = Plan::between(
            Mode::Read,
            &current,
            current.root(name, None).unwrap(),
            &[],
            &old,
            old.root(name, None).unwrap(),
            &[],
        )
        .unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&read));
        let mut bytes = Buffer::with_capacity(128);
        read.convert(&record, &mut bytes, &mut work).unwrap();
        assert_eq!(bytes.as_slice(), record.as_ref(), "earlier choices keep their tags and payloads");
    }
}
