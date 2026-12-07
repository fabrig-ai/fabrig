//! A goal's red families (protocol/store.md, 2).
use super::fixtures;
use crate::{Undecodable, keys, records, v25};
use skein_codec::Record;
use skein_lib::{List, Writer};
use temper_engine_domain_forge_vocabulary as d;

fn row() -> d::Red {
    d::Red {
        goal: 7,
        key: b"test a::t x".as_slice().into(),
        head: Box::new([4; 20]),
        why: b"base".as_slice().into(),
        by: d::Recorder::Task(7),
        at: 9,
        generation: 1,
    }
}
fn filled(byte: u8, len: u32) -> Box<[u8]> {
    let mut out = List::with_capacity(len);
    for _ in 0..len {
        out.push(byte).unwrap();
    }
    out.into_boxed()
}
#[test]
fn red_families_have_golden_keys_and_record_bytes() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for (by, tag) in [(d::Recorder::Task(7), 0), (d::Recorder::Party(7), 1)] {
        let red = row();
        let stored = d::Stored::Red(d::Red { by, ..red.clone() });
        // Literal field framing, independent of the generated codec.
        let mut golden = Writer::new(83);
        golden.put(&[0, 25, 43]).unwrap();
        golden.put(&7_u64.to_be_bytes()).unwrap();
        golden.put(b"\0\0\0\x0btest a::t x").unwrap();
        golden.put(b"\0\0\0\x14").unwrap();
        golden.put(&[4; 20]).unwrap();
        golden.put(b"\0\0\0\x04base").unwrap();
        golden.put(&[tag]).unwrap();
        golden.put(&7_u64.to_be_bytes()).unwrap();
        golden.put(&9_u64.to_be_bytes()).unwrap();
        golden.put(&1_u64.to_be_bytes()).unwrap();
        let golden = golden.finish();
        assert_eq!(records::encode(&stored), golden);
        let key = keys::encode(&d::stored_key(&stored), u32::MAX).unwrap();
        assert_eq!(key.as_ref(), b"\x2c\0\0\0\0\0\0\0\x07test a::t x\0\0");
        assert_eq!(keys::decode(&key, &fixtures::LIMITS), Some(d::Key::Red { goal: 7, key: red.key }));
        assert_eq!(records::row(&key, &golden, &bounds), Ok(stored));
    }
    let number = d::Stored::RedNumber { last: u64::MAX };
    let key = keys::encode(&d::stored_key(&number), u32::MAX).unwrap();
    assert_eq!(key.as_ref(), &[45]);
    assert_eq!(keys::decode(&key, &fixtures::LIMITS), Some(d::Key::RedNumber));
    let golden = b"\0\x19\x2c\xff\xff\xff\xff\xff\xff\xff\xff";
    assert_eq!(records::encode(&number).as_ref(), golden);
    assert_eq!(records::row(&key, golden, &bounds), Ok(number));
}
#[test]
fn red_decoding_checks_key_why_head_and_configured_byte_bounds() {
    for cap in [1, 256, 1024] {
        let limits = d::Limits { red_key_bytes: cap, ..fixtures::LIMITS };
        let bounds = crate::bounds(&limits, limits.client.op_bytes).unwrap();
        for width in [20, 32] {
            let red = d::Red { key: filled(b'k', cap), why: filled(b'w', 256), head: filled(7, width), ..row() };
            let stored = d::Stored::Red(red);
            let bytes = records::encode(&stored);
            let key = keys::encode(&d::stored_key(&stored), u32::MAX).unwrap();
            assert_eq!(records::row(&key, &bytes, &bounds), Ok(stored.clone()));
            let wrong = keys::encode(&d::Key::Red { goal: 8, key: filled(b'k', cap) }, u32::MAX).unwrap();
            assert_eq!(records::row(&wrong, &bytes, &bounds), Err(Undecodable::Malformed));
            for end in 0..bytes.len() {
                assert_eq!(records::decode(bytes.get(..end).unwrap(), &bounds), Err(Undecodable::Malformed));
            }
            if cap < 1024 {
                let d::Stored::Red(mut red) = stored else { unreachable!() };
                red.key = filled(b'k', cap + 1);
                let stored = d::Stored::Red(red);
                assert_eq!(records::decode(&records::encode(&stored), &bounds), Err(Undecodable::Malformed));
                assert_eq!(keys::decode(&keys::encode(&d::stored_key(&stored), u32::MAX).unwrap(), &limits), None);
            }
        }
        let worst = d::Key::Red { goal: u64::MAX, key: filled(0, cap) };
        let length = u32::try_from(keys::encode(&worst, u32::MAX).unwrap().len()).unwrap();
        assert!(keys::largest(&limits).unwrap() >= length);
    }
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for key in [b"".as_slice(), b" a", b"a ", b"a\nb", b"a\tb", b"a\0b", b"\xff", b"\xc2\xa0a"] {
        let stored = d::Stored::Red(d::Red { key: key.into(), ..row() });
        assert_eq!(records::decode(&records::encode(&stored), &bounds), Err(Undecodable::Malformed));
        assert_eq!(keys::decode(&keys::encode(&d::stored_key(&stored), u32::MAX).unwrap(), &fixtures::LIMITS), None);
    }
    for why in [b"".as_slice(), b"a\nb", b"a\tb", b"\xff"] {
        let stored = d::Stored::Red(d::Red { why: why.into(), ..row() });
        assert_eq!(records::decode(&records::encode(&stored), &bounds), Err(Undecodable::Malformed));
    }
    for width in [0, 19, 21, 31] {
        let stored = d::Stored::Red(d::Red { head: filled(1, width), ..row() });
        assert_eq!(records::decode(&records::encode(&stored), &bounds), Err(Undecodable::Malformed));
    }
    for (key, head, why) in [(1025, 20, 1), (1, 33, 1), (1, 20, 257)] {
        v25::Red {
            goal: 7,
            key: filled(b'k', key),
            head: filled(1, head),
            why: filled(b'w', why),
            by: v25::Recorder::Task(v25::Number { number: 7 }),
            at: 1,
            generation: 1,
        }
        .encode(&v25::CEILINGS)
        .unwrap_err();
    }
}
fn golden_red() -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        7_u64.to_be_bytes().as_slice(),
        b"\0\0\0\x0btest a::t x",
        b"\0\0\0\x14",
        &[4; 20],
        b"\0\0\0\x04base",
        b"\0",
        &7_u64.to_be_bytes(),
        &9_u64.to_be_bytes(),
        &1_u64.to_be_bytes(),
    ])
}
#[test]
fn named_red_answers_have_golden_bytes_and_charge_every_snapshot() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let outcomes = [
        (
            Ok(d::RedOutcome::Recorded {
                head: Box::new([5; 20]),
                recorded: d::RedRecorded { generation: 2, replaced: None },
            }),
            skein_lib::bytes::concat(&[b"\0\0\0\0\x14".as_slice(), &[5; 20], &2_u64.to_be_bytes(), b"\0"]),
        ),
        (
            Ok(d::RedOutcome::Recorded {
                head: Box::new([5; 32]),
                recorded: d::RedRecorded { generation: 2, replaced: Some(row()) },
            }),
            skein_lib::bytes::concat(&[
                b"\0\0\0\0\x20".as_slice(),
                &[5; 32],
                &2_u64.to_be_bytes(),
                b"\x01",
                &golden_red(),
            ]),
        ),
        (Ok(d::RedOutcome::Ended(row())), skein_lib::bytes::concat(&[b"\x01".as_slice(), &golden_red()])),
        (Err(d::RedRefusal::NoGoal), b"\x02\0".as_slice().into()),
        (Err(d::RedRefusal::Full { bound: 64 }), b"\x02\x01\0\0\0\x40".as_slice().into()),
        (Err(d::RedRefusal::NoSuch), b"\x02\x02".as_slice().into()),
    ];
    for (result, body) in outcomes {
        let row = d::Stored::Call {
            key: d::NamedCall { task: 7, attempt: 1, completion: 2, position: 3 },
            answer: d::CallPayload::Red(Box::new(d::RedReply {
                goal: 7,
                key: b"test a::t x".as_slice().into(),
                result,
            })),
        };
        let golden = skein_lib::bytes::concat(&[
            b"\0\x19\0".as_slice(),
            &7_u64.to_be_bytes(),
            &1_u64.to_be_bytes(),
            &2_u32.to_be_bytes(),
            &3_u32.to_be_bytes(),
            b"\x06",
            &7_u64.to_be_bytes(),
            b"\0\0\0\x0btest a::t x",
            &body,
        ]);
        assert_eq!(records::encode(&row).as_ref(), golden.as_ref());
        assert_eq!(records::decode(&golden, &bounds), Ok(row.clone()));
        let meter = skein_world::domain::heap::Meter::new();
        meter.start();
        let cloned = row.clone();
        let held = meter.end().held();
        assert_eq!(d::stored_bytes(&cloned), Some(held));
        drop(cloned);
        for end in 0..golden.len() {
            assert_eq!(records::decode(golden.get(..end).unwrap(), &bounds), Err(Undecodable::Malformed));
        }
    }
}
#[test]
fn red_passes_have_golden_keys_and_bytes_and_admit_only_bounded_matching_keys() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let row = d::Stored::RedPass(d::RedPass { change: 7, key: b"key".as_slice().into(), generation: 5 });
    let key = keys::encode(&d::stored_key(&row), u32::MAX).unwrap();
    assert_eq!(key.as_ref(), b"\x2e\0\0\0\0\0\0\0\x07key\0\0");
    let golden =
        skein_lib::bytes::concat(&[b"\0\x19\x2d", &7_u64.to_be_bytes(), b"\0\0\0\x03key", &5_u64.to_be_bytes()]);
    assert_eq!(records::encode(&row), golden);
    assert_eq!(records::row(&key, &golden, &bounds), Ok(row));
    let wrong = keys::encode(&d::Key::RedPass { change: 8, key: b"key".as_slice().into() }, u32::MAX).unwrap();
    assert_eq!(records::row(&wrong, &golden, &bounds), Err(Undecodable::Malformed));
    for len in [fixtures::LIMITS.red_key_bytes, fixtures::LIMITS.red_key_bytes + 1] {
        let row = d::Stored::RedPass(d::RedPass { change: u64::MAX, key: filled(b'k', len), generation: 0 });
        let key = keys::encode(&d::stored_key(&row), u32::MAX).unwrap();
        assert_eq!(keys::decode(&key, &fixtures::LIMITS).is_some(), len == fixtures::LIMITS.red_key_bytes);
        assert_eq!(records::decode(&records::encode(&row), &bounds).is_ok(), len == fixtures::LIMITS.red_key_bytes);
    }
}
pub(super) fn finding() -> d::Finding {
    d::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: 1,
        number: 2,
        kind: d::FindingKind::Flake,
        severity: d::Severity::Low,
        area: None,
        state: d::FindingState::New,
        title: b"t".as_slice().into(),
        body: b"b".as_slice().into(),
        filer: d::Filer::Task(7),
        at: skein_lib::Wall::from_nanos(9),
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        seen: None,
        blame: None,
        repair: None,
        cleared: None,
    }
}
#[test]
fn an_unclaimed_finding_keeps_its_return_reason_without_a_hander() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let stored = d::Stored::Finding(d::Finding {
        kind: d::FindingKind::Qa,
        why: Some(b"routed after goal 41's landing".as_slice().into()),
        ..finding()
    });
    assert_eq!(records::decode(&records::encode(&stored), &bounds), Ok(stored));
}

#[test]
fn returned_red_findings_keep_their_why_without_a_hander() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let why: Box<[u8]> = b"repair goal 41 ended and slow run 3 still fails 1 of its tests".as_slice().into();
    let id: Box<[u8]> = b"suite.alpha".as_slice().into();
    let mut row = finding();
    row.kind = d::FindingKind::Red;
    row.signature = Some(d::FindingSignature {
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        source: b"slow".as_slice().into(),
        ids: Box::new([id.clone()]),
        first: Box::new([]),
        many: false,
    });
    row.blame = Some(d::FindingBlame { strength: d::BlameStrength::Unblamed, landings: Box::new([]), moved: None });
    row.why = Some(why);
    let malformed = d::Stored::Finding(row.clone());
    assert_eq!(records::decode(&records::encode(&malformed), &bounds), Err(Undecodable::Malformed), "no judging");

    row.repair = Some(d::FindingRepair {
        answered: false,
        goal: 41,
        made: true,
        attempts: 1,
        cancelled: false,
        failing: Box::new([id]),
        until: None,
        judging: None,
    });
    let stored = d::Stored::Finding(row.clone());
    let key = keys::encode(&d::stored_key(&stored), u32::MAX).unwrap();
    assert_eq!(records::row(&key, &records::encode(&stored), &bounds), Ok(stored), "returned by judging");

    row.state = d::FindingState::Routed;
    row.goal = Some(42);
    let repair = row.repair.as_mut().unwrap();
    repair.goal = 42;
    repair.attempts = 2;
    repair.until = Some(skein_lib::Wall::from_nanos(500));
    let stored = d::Stored::Finding(row.clone());
    assert_eq!(records::row(&key, &records::encode(&stored), &bounds), Ok(stored), "retry retains the why");

    row.why = None;
    row.hander = Some(d::Filer::Task(7));
    let malformed = d::Stored::Finding(row);
    assert_eq!(records::decode(&records::encode(&malformed), &bounds), Err(Undecodable::Malformed), "no why");
}

fn finding_prefix() -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        &1_u32.to_be_bytes(),
        &2_u32.to_be_bytes(),
        b"\x01\0\0\0",
        b"\0\0\0\x01t",
        b"\0\0\0\x01b",
        b"\0",
        &7_u64.to_be_bytes(),
        &9_u64.to_be_bytes(),
        b"\0\0\0\0",
    ])
}
#[test]
fn finding_options_have_golden_bytes_validate_signatures_and_charge_their_owned_bytes() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for options in [false, true] {
        let mut row = finding();
        if options {
            row.signature = Some(d::FindingSignature {
                repository: skein_forge::api::Repository { forge: 1, repository: 2 },
                source: b"check".as_slice().into(),
                ids: Box::new([b"key".as_slice().into()]),
                first: Box::default(),
                many: false,
            });
            row.seen = Some(1);
        }
        let options: &[u8] = if options {
            b"\x01\0\x01\0\0\0\x02\0\0\0\x05check\0\0\0\x01\0\0\0\x03key\0\0\0\0\0\x01\0\0\0\x01"
        } else {
            b"\0\0"
        };
        let golden =
            skein_lib::bytes::concat(&[b"\0\x19\x25", &finding_prefix(), options, b"\0\0\0\0\0\0", b"\0\0\0\0\0\0\0"]);
        let stored = d::Stored::Finding(row.clone());
        assert_eq!(records::encode(&stored), golden);
        assert_eq!(records::decode(&golden, &bounds), Ok(stored));
        let meter = skein_world::domain::heap::Meter::new();
        meter.start();
        let cloned = d::Stored::Finding(row.clone());
        let held = meter.end().held();
        assert_eq!(d::stored_bytes(&cloned), Some(held));
    }
    let repo = skein_forge::api::Repository { forge: 1, repository: 2 };
    let many = d::Stored::Finding(d::Finding {
        signature: Some(d::FindingSignature {
            repository: repo,
            source: b"focused".as_slice().into(),
            ids: Box::new([]),
            first: Box::default(),
            many: true,
        }),
        ..finding()
    });
    assert_eq!(records::decode(&records::encode(&many), &bounds), Ok(many));
    for signature in [
        d::FindingSignature {
            repository: repo,
            source: b"focused".as_slice().into(),
            ids: Box::new([b"key".as_slice().into()]),
            first: Box::default(),
            many: true,
        },
        d::FindingSignature {
            repository: repo,
            source: Box::default(),
            ids: Box::new([b"a".as_slice().into()]),
            first: Box::default(),
            many: false,
        },
        d::FindingSignature {
            repository: repo,
            source: b"check".as_slice().into(),
            ids: Box::new([]),
            first: Box::default(),
            many: false,
        },
        d::FindingSignature {
            repository: repo,
            source: b"check".as_slice().into(),
            ids: Box::new([b"b".as_slice().into(), b"a".as_slice().into()]),
            first: Box::default(),
            many: false,
        },
        d::FindingSignature {
            repository: repo,
            source: b"check".as_slice().into(),
            ids: Box::new([b"a".as_slice().into(), b"a".as_slice().into()]),
            first: Box::default(),
            many: false,
        },
    ] {
        let row = d::Stored::Finding(d::Finding { signature: Some(signature), ..finding() });
        assert_eq!(records::decode(&records::encode(&row), &bounds), Err(Undecodable::Malformed));
    }
    let row = d::Stored::Finding(d::Finding { seen: Some(0), ..finding() });
    assert_eq!(records::decode(&records::encode(&row), &bounds), Err(Undecodable::Malformed));
}

#[test]
fn a_finding_holding_round_trips_and_rejects_an_invalid_due() {
    use d::findings::{DeferUntil, FindingHeard};
    use d::{FindingHolding, HoldingState};
    use skein_lib::Wall;
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let since = Wall::from_nanos(23);
    let delivered = FindingHolding {
        generation: 1,
        holder: Some(7),
        since,
        state: HoldingState::Delivered,
        due: Some(Wall::from_nanos(1_800_000_000_023)),
        raised: false,
        heard: None,
    };
    for (state, due, raised) in [
        (HoldingState::Delivered, delivered.due, false),
        (HoldingState::Blocked, delivered.due, false),
        (HoldingState::Blocked, None, true),
        (HoldingState::Heard { attempt: 9, at: Wall::from_nanos(24) }, None, false),
        (
            HoldingState::Deferred { until: DeferUntil::Answer { question: 3 }, words: b"asked".as_slice().into() },
            None,
            false,
        ),
        (
            HoldingState::Deferred { until: DeferUntil::Task { task: 3 }, words: b"waiting".as_slice().into() },
            None,
            false,
        ),
        (
            HoldingState::Deferred {
                until: DeferUntil::At { at: Wall::from_nanos(24) },
                words: b"grouping".as_slice().into(),
            },
            None,
            false,
        ),
    ] {
        let heard = if let HoldingState::Deferred { until: DeferUntil::At { .. }, .. } = state {
            Some(FindingHeard { attempt: 9, at: since })
        } else {
            None
        };
        let holding = FindingHolding { state, due, raised, heard, ..delivered.clone() };
        let stored = d::Stored::Finding(d::Finding { holding: Some(holding), ..finding() });
        assert_eq!(records::decode(&records::encode(&stored), &bounds), Ok(stored));
    }
    let mut settled = delivered.clone();
    assert_eq!(settled.settle(), Some((7, 1)));
    let settled = d::Stored::Finding(d::Finding { holding: Some(settled), ..finding() });
    assert_eq!(records::decode(&records::encode(&settled), &bounds), Ok(settled));
    let invalid = d::Stored::Finding(d::Finding {
        holding: Some(FindingHolding { state: HoldingState::Heard { attempt: 9, at: since }, ..delivered }),
        ..finding()
    });
    assert_eq!(records::decode(&records::encode(&invalid), &bounds), Err(Undecodable::Malformed));
}

#[test]
fn a_finding_keeps_member_provenance_and_defaults_it_in_the_earlier_layout() {
    let mut row = finding();
    row.kind = d::FindingKind::Red;
    row.filed_tests = Some(2);
    row.blame = Some(d::FindingBlame {
        strength: d::BlameStrength::Owned,
        landings: Box::new([d::BlamedLanding {
            commit: [7; 32],
            goals: Box::new([d::BlamedGoal { goal: 20, milestone: Some(30), person: None }]),
            members: Box::new([d::BlamedMember { change: 42, piece: Some(40) }]),
        }]),
        moved: None,
    });
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let stored = d::Stored::Finding(row.clone());
    assert_eq!(records::decode(&records::encode(&stored), &bounds), Ok(stored.clone()));

    let before = fixtures::layouts::BINARY.replacen(" members: list 64 BlamedMember = []", "", 1).replacen(
        " filed_tests: option u32 = none",
        "",
        1,
    );
    let mut before = super::dev_layouts::Dev::with_layout(&before);
    let old = before.row(&stored, "finding");
    row.filed_tests = None;
    row.blame.as_mut().unwrap().landings[0].members = Box::new([]);
    assert_eq!(before.read(&old, "finding"), d::Stored::Finding(row));
}
