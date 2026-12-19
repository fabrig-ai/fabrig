//! A judging change asks its gate at the round prefix and acts on the verdict there.
use super::*;
use crate::{Judgement, Way};

const GATE: u64 = 9;
const LANDING: u64 = 8;

fn judging() -> Change {
    let mut c = change(State::Judging {
        head: HEAD,
        ready_since: at(0),
        asked: Box::new([]),
        target: Judgement {
            rule_paths: None,
            landing: LANDING,
            round: 1,
            pull: 2,
            branch: b"candidate".as_slice().into(),
            base: b"main".as_slice().into(),
            prefix: NEW,
        },
    });
    c.way = Way::Turn;
    c.ready_since = Some(at(0));
    c.gates = Box::new([Gate {
        number: GATE,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: true,
    }]);
    c
}

fn report(head: [u8; 32], status: Status) -> Box<[GateReport]> {
    Box::new([GateReport { revision: 0, number: GATE, head, status }])
}

#[test]
fn a_judging_change_asks_its_gate_at_the_prefix_once_then_waits_for_the_verdict() {
    let f = Facts { landing: Some(LANDING), gates: report(HEAD, Status::Passed), ..facts() };
    let asked = decide(&judging(), &f, &heard());
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Gate { number: GATE, head: NEW }));
    let State::Judging { asked: numbers, target, .. } = &asked.change.state else { panic!("still judging") };
    assert_eq!((numbers.as_ref(), target.prefix), (&[GATE][..], NEW));
    let waiting = decide(&asked.change, &f, &heard());
    assert!(matches!(waiting.decision, Decision::Wait { .. }), "asked once: {:?}", waiting.decision);
    assert_eq!(waiting.change.state, asked.change.state);
}

#[test]
fn a_verdict_at_the_prefix_returns_the_change_to_ready_or_sends_it_to_repair() {
    let passed = Facts { landing: Some(LANDING), gates: report(NEW, Status::Passed), ..facts() };
    let mut c = judging();
    let State::Judging { asked, .. } = &mut c.state else { panic!("judging") };
    *asked = Box::new([GATE]);
    let next = decide(&c, &passed, &heard());
    assert!(matches!(next.change.state, State::Ready { head: HEAD, .. }), "{:?}", next.change.state);
    assert_eq!(next.change.ready_since, Some(at(0)));

    let failed = Facts { gates: report(NEW, Status::Failed), ..passed };
    let next = decide(&c, &failed, &heard());
    assert_eq!(next.decision, Decision::Delegate(Delegate::Repair(Repair::Gate(GATE))));
    assert_eq!(next.change.ready_since, Some(at(0)), "its place in the queue is kept");
}
