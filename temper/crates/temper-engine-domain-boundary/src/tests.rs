use crate::{Decision, Delivery, Deployment, Key, Record, Write, accept_routed};
use skein_lib::Queue;
use step_journal_fixture::{Journal, accept, ack, acknowledged, commit, resume as resume_journal};
use temper_engine_step_kit::journal::{DEPLOYMENT, LIMITS, bytes, turn};

temper_engine_step_kit::journal_fixture!(crate);

#[test]
fn rejected_payloads_are_returned_without_replacing_admitted_ownership() {
    let mut j = Journal::new(DEPLOYMENT, &LIMITS);
    let mut d = Decision::decide(&mut j.inner, &LIMITS);
    d.write(&LIMITS, turn(1, 3)).unwrap();
    let refused = d.write(&LIMITS, turn(1, 65)).unwrap_err();
    assert_eq!(refused, turn(1, 65));
    let refused = d.deliver(&LIMITS, Delivery::Result { person: 1, task: 1, words: bytes(33) }).unwrap_err();
    let Delivery::Result { words, .. } = refused else {
        panic!("result");
    };
    assert_eq!(words.len(), 33);
    assert!(
        d.write(&LIMITS, Write::Erase(Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment))))
            .is_err()
    );
    let mut out = Queue::with_capacity(1);
    accept(&mut j, &LIMITS, d, &mut out).unwrap();
    let (_, writes) = commit(&mut out);
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[1], turn(1, 3));
    step_journal_fixture::committed(&mut j, 1);
    resume_journal(&mut j, &mut out);
    assert!(out.is_empty());
}

#[test]
fn a_decision_past_the_store_write_edge_stops_the_root_journal() {
    for writes in [LIMITS.writes] {
        let mut journal = Journal::new(DEPLOYMENT, &LIMITS);
        let mut out = Queue::with_capacity(1);
        let mut decision = Decision::decide(&mut journal.inner, &LIMITS);
        for number in 1..writes {
            decision.write(&LIMITS, turn(number, 1)).expect("reserved write room");
        }
        decision.deliver(&LIMITS, ack(1)).unwrap();
        let refused = turn(writes, 1);
        let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(row)))) = &refused
        else {
            panic!("turn");
        };
        let address = row.transcript.as_ptr();
        let refused = crate::decision::carry_write(&mut decision, &LIMITS, refused).unwrap_err();
        let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(row)))) = refused
        else {
            panic!("original refused turn");
        };
        assert_eq!(row.transcript.as_ptr(), address, "refusal moves the original payload back");
        assert_eq!(row.turn, writes);
        accept(&mut journal, &LIMITS, decision, &mut out).expect("overrun is accepted to stop");
        assert!(journal.stopped());
        resume_journal(&mut journal, &mut out);
        assert!(out.is_empty(), "no partial commit or held delivery escapes an overrun");
        assert!(journal.inner.stopped());
    }
}

#[test]
fn decisions_keep_the_header_and_release_exactly_the_admitted_deliveries() {
    for (write_count, deliveries, persist_header) in [
        (0, 0, false),
        (0, 2, false),
        (1, 0, true),
        (1, 2, true),
        (1, 2, false),
        (3, 0, true),
        (3, 2, true),
        (3, 2, false),
    ] {
        let mut journal = Journal::bootstrap(DEPLOYMENT.id, &LIMITS);
        let mut decision = Decision::decide(&mut journal.inner, &LIMITS);
        for number in 1..write_count {
            crate::decision::carry_write(&mut decision, &LIMITS, turn(number, 1)).unwrap();
        }
        for number in 1..=deliveries {
            crate::decision::carry_delivery(&mut decision, &LIMITS, ack(number));
        }
        let header = Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
            DEPLOYMENT,
        ))));
        assert_eq!(decision.write(&LIMITS, header.clone()), Err(header), "caller cannot own the header slot");
        accept_routed(&mut journal.inner, &mut journal.counters, &LIMITS, decision, persist_header).unwrap();
        let mut out = Queue::with_capacity(1);
        if write_count <= 1 && !persist_header {
            assert!(crate::decision::commit(&mut journal.inner, &LIMITS).is_none());
            assert!(journal.counters.dirty(), "read-only store terminals never persist the dirty header");
        } else {
            out.push(crate::decision::commit(&mut journal.inner, &LIMITS).unwrap());
            let (number, writes) = commit(&mut out);
            assert_eq!((number, writes.len()), (1, usize::try_from(write_count).unwrap()));
            assert_eq!(
                writes[0],
                Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
                    Deployment { commits: 1, ..DEPLOYMENT }
                ))))
            );
            for number in 1..write_count {
                assert_eq!(writes[usize::try_from(number).unwrap()], turn(number, 1));
            }
            resume_journal(&mut journal, &mut out);
            assert!(out.is_empty(), "held effects wait for the header's commit");
            step_journal_fixture::committed(&mut journal, number);
        }
        for number in 1..=deliveries {
            resume_journal(&mut journal, &mut out);
            assert_eq!(acknowledged(&mut out), number, "each admitted delivery releases once, in order");
        }
        resume_journal(&mut journal, &mut out);
        assert!(out.is_empty());
        assert!(!journal.stopped());
    }
}
