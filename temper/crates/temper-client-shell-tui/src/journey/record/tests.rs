//! Ordered start facts without constructing a host (client/tui/journeys.md, 3.2).
use super::*;
use crate::journey::tests::fixture;
use crate::journey::{Replay, lines, replay::facts};
use fixture::written;

#[test]
fn setup_and_log_fields_are_strict() {
    for bad in [b"set-up extra\n".as_slice(), b"box-log\n", b"box-log bare\n", b"box-log \"path\" extra\n"] {
        assert!(lines(bad).is_err(), "strict start-fact fields: {bad:?}");
    }
}

#[test]
fn setup_and_log_facts_are_ordered_and_optional() {
    // Journey, seed, clocks, screen and address precede the optional facts.
    const FACTS_AT: usize = 5;
    // With box, front, setup and log present, these lie after front, log and start.
    const AFTER_FRONT: usize = 7;
    const AFTER_LOG: usize = 9;
    const AFTER_START: usize = 11;
    for (set_up, log) in fixture::SETUPS {
        let given = fixture::setup(set_up, log);
        let recorder = Recorder::new(&given);
        let mut records = lines(&recorder.file).expect("start records");
        let mut expected = vec![Line::Box, Line::Front];
        if set_up {
            expected.push(Line::SetUp);
        }
        if !log.is_empty() {
            expected.push(Line::BoxLog(log.into()));
        }
        assert!(
            records.get(FACTS_AT..FACTS_AT + expected.len()) == Some(expected.as_slice()),
            "facts follow address in order"
        );
        let (read, _) = facts(&records).expect("ordered facts");
        assert_eq!(read.set_up, set_up);
        assert_eq!(read.box_log.as_ref(), log);
        // An otherwise well-formed envelope lets the reader reject facts misplaced in the body too.
        records.extend([
            Line::Turn { now: Time::from_nanos(1), wall: Wall::from_nanos(1) },
            Line::Start,
            Line::Read,
            Line::Deadline(None),
            Line::Mark(None),
            Line::End(None),
        ]);
        if set_up && !log.is_empty() {
            for (at, insert) in
                [(AFTER_FRONT, Line::SetUp), (AFTER_LOG, Line::BoxLog(log.into())), (AFTER_START, Line::SetUp)]
            {
                let mut bad = records.clone();
                bad.insert(at, insert);
                assert!(Replay::new(&written(&bad)).is_err(), "repeated or misplaced fact");
            }
            let mut bad = records.clone();
            bad.swap(AFTER_FRONT, AFTER_FRONT + 1);
            assert!(Replay::new(&written(&bad)).is_err(), "box-log cannot precede set-up");
        }
    }
}

#[test]
fn site_is_an_optional_ordered_front_fact() {
    for bad in [b"site\n".as_slice(), b"site bare\n", b"site \"localhost:9443\" extra\n"] {
        assert!(lines(bad).is_err(), "strict site field: {bad:?}");
    }
    let site = b"localhost:9443".as_slice();
    assert!(lines(&written(&[Line::Site(site.into())])).expect("site line") == [Line::Site(site.into())]);
    assert_eq!(written(&[Line::Site(site.into())]).as_ref(), b"site \"localhost:9443\"\n");
    let log = b"/data/box/logs/box.log".as_slice();
    let mut given = fixture::setup(true, log);
    assert!(facts(&lines(&Recorder::new(&given).file).unwrap()).unwrap().0.site.is_empty(), "older facts read");
    given.site = site.into();
    let mut records = lines(&Recorder::new(&given).file).expect("start facts");
    let at = records.len() - 1;
    assert!(records[(at - 2)..] == [Line::SetUp, Line::BoxLog(log.into()), Line::Site(site.into())]);
    assert_eq!(facts(&records).expect("ordered facts").0.site.as_ref(), site);
    records.extend([
        Line::Turn { now: Time::from_nanos(1), wall: Wall::from_nanos(1) },
        Line::Start,
        Line::Read,
        Line::Deadline(None),
        Line::End(None),
    ]);
    assert!(Replay::new(&written(&records)).is_ok());
    let mut without_front = records.clone();
    without_front.retain(|line| !matches!(line, Line::Front | Line::SetUp | Line::BoxLog(_)));
    assert!(Replay::new(&written(&without_front)).is_err(), "site is a front fact");
    for inserted in [at, at - 1, at + 3] {
        let mut bad = records.clone();
        bad.insert(inserted, Line::Site(site.into()));
        assert!(Replay::new(&written(&bad)).is_err(), "repeated or misplaced site");
    }
}
