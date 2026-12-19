use super::*;
use crate::{Ask, Handed, Took, Way};

const STALL_GATE: u64 = 1;

fn held_at_gate(way: Way) -> Change {
    let mut held = change(State::Held {
        was: Box::new(State::Gating { head: HEAD, asked: Box::new([STALL_GATE]) }),
        hold: crate::Hold::new(Cause::Stalled, at(1)),
    });
    held.way = way;
    held.gates = Box::new([Gate {
        number: STALL_GATE,
        kind: GateKind::Check,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    held
}

fn pending_gate(head: [u8; 32]) -> Box<[GateReport]> {
    Box::new([GateReport { revision: 0, number: STALL_GATE, head, status: Status::Pending }])
}

fn moved_head() -> Facts {
    Facts { pull: Pull::Open { head: NEW }, ..moved_branch(false) }
}

#[test]
fn a_released_turn_change_waits_from_taking_its_moved_head() {
    let lifted = released(&held_at_gate(Way::Turn), at(1));
    let fresh = Facts { gates: pending_gate(NEW), ..moved_head() };
    let taken = step(&lifted, &fresh, &heard(), at(100), &LIMITS);
    assert_eq!(taken.decision, Decision::None);
    assert_eq!(taken.change.state, State::Gating { head: NEW, asked: Box::new([]) });
    assert_eq!(taken.change.since, at(100));
    assert_stall(&taken.change, &fresh, at(129), at(130));
}

#[test]
fn a_released_queue_change_checks_its_moved_head_with_a_fresh_stall() {
    let lifted = released(&held_at_gate(Way::Queue), at(1));
    let fresh = Facts { ci: Ci { head: NEW, status: Status::Pending }, ..moved_head() };
    let taken = step(&lifted, &fresh, &heard(), at(100), &LIMITS);
    assert_eq!(taken.decision, Decision::None);
    assert_eq!(taken.change.state, State::Checking { head: NEW });
    assert_eq!(taken.change.since, at(100));
    assert_stall(&taken.change, &fresh, at(129), at(130));
}

#[test]
fn a_released_change_on_the_same_head_still_counts_from_the_release() {
    let lifted = released(&held_at_gate(Way::Turn), at(1));
    let fresh = Facts { gates: pending_gate(HEAD), ..facts() };
    let resumed = step(&lifted, &fresh, &heard(), at(10), &LIMITS);
    assert_eq!(resumed.decision, Decision::None);
    assert_eq!(resumed.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    assert_eq!(resumed.change.since, at(1));
    assert_stall(&resumed.change, &fresh, at(30), at(31));
}

fn assert_stall(change: &Change, fresh: &Facts, before: Wall, bound: Wall) {
    let waiting = step(change, fresh, &heard(), before, &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: Some(bound) });
    assert_eq!(waiting.change.since, change.since);
    let stopped = step(&waiting.change, fresh, &heard(), bound, &LIMITS);
    assert_eq!(stopped.decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_release_resets_only_its_causes_allowance() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let authority = AuthorityHold {
        recovery: AuthorityRecovery { task: 7, spec: 0, hold: 2, tasks: 2 },
        lack: AuthorityLack::Tasks,
        had: 0,
        released: false,
    };
    for (cause, repairs, expected) in [
        (Cause::Repairs, 80, (0, 2, 3)),
        (Cause::Resolutions, 5, (5, 0, 3)),
        (Cause::Updates, 5, (5, 2, 0)),
        (Cause::Stalled, 5, (5, 2, 3)),
        (Cause::Runner, 5, (5, 2, 3)),
        (Cause::RedStands, 5, (5, 2, 3)),
        (Cause::CloseRefused, 5, (5, 2, 3)),
        (Cause::Rejected, 5, (5, 2, 3)),
        (Cause::Questions, 5, (5, 2, 3)),
        (Cause::Authority(authority), 5, (5, 2, 3)),
        (Cause::BranchMoved, 5, (5, 2, 3)),
        (Cause::BranchMissing, 5, (5, 2, 3)),
        (Cause::PullClosed, 5, (5, 2, 3)),
        (Cause::Retargeted, 5, (5, 2, 3)),
        (Cause::Failed, 5, (5, 2, 3)),
    ] {
        let mut held = change(State::Held {
            was: Box::new(State::Gating { head: HEAD, asked: Box::new([9]) }),
            hold: crate::Hold::new(cause, at(3)),
        });
        (held.repairs, held.resolutions, held.updates) = (repairs, 2, 3);
        held.gate_failures = Box::new([GateFailure { number: 9, count: 2 }]);
        held.clean = Box::new([HEAD]);
        let lifted = released(&held, at(10));
        let released = if cause.kind() == crate::Kind::Judgement {
            step(&lifted, &facts(), &heard(), at(10), &LIMITS).change
        } else {
            lifted
        };
        assert_eq!((released.repairs, released.resolutions, released.updates), expected, "{cause:?}");
        assert!(released.gate_failures.is_empty(), "{cause:?}");
        assert!(released.clean.is_empty(), "{cause:?}");
        assert_eq!(released.since, at(10), "{cause:?}");
    }
}

#[test]
fn a_release_takes_an_owed_landed_prefix_before_resetting() {
    let mut held = change(State::Held {
        was: Box::new(State::Ready { head: HEAD, ready_since: at(1) }),
        hold: crate::Hold::new(Cause::Repairs, at(3)),
    });
    held.way = Way::Turn;
    held.repairs = 80;
    let fresh = Facts {
        ask: Some(Handed { number: 1, landing: 19, round: 1, ask: Ask::Landed { prefix: MERGE } }),
        landing: Some(19),
        pull: Pull::Closed,
        ..facts()
    };
    let next = decide(&held, &fresh, &Heard { released: true, ..heard() });
    assert_eq!(next.took, Some(Took::Taken(1)));
    assert_eq!(next.decision, Decision::Finish { merge: MERGE });
    assert_eq!(next.change.repairs, 80, "the landing settled before starting another episode");
}

#[test]
fn a_release_keeps_a_landings_repair_ask() {
    let mut held = change(State::Held {
        was: Box::new(State::Ready { head: HEAD, ready_since: at(1) }),
        hold: crate::Hold::new(Cause::Repairs, at(3)),
    });
    held.way = Way::Turn;
    held.repairs = LIMITS.repairs;
    let why = Repair::LandingAt { gate: 1, candidate: MERGE, settled: None, below: None };
    let fresh = Facts {
        ask: Some(Handed {
            number: 1,
            landing: 19,
            round: 1,
            ask: Ask::Repair { gate: 1, candidate: MERGE, settled: None, below: None },
        }),
        landing: Some(19),
        ..facts()
    };
    let recovered = decide(&held, &fresh, &Heard { released: true, ..heard() });
    let asked = decide(&recovered.change, &fresh, &heard());
    assert_eq!(asked.took, Some(Took::Taken(1)));
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Repair(why)));
    assert_eq!(asked.change.repairs, 1);
}

#[test]
fn a_persons_rejection_needs_a_new_answer_and_a_release() {
    let gate = Gate { number: 9, kind: GateKind::Person, freshness: Freshness::Exact, blocking: true, eager: false };
    let mut live = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    live.gates = Box::new([gate]);
    let mut read = Facts {
        gates: Box::new([GateReport { number: 9, head: HEAD, status: Status::Failed, revision: 0 }]),
        ..facts()
    };
    let stopped = decide(&live, &read, &heard());
    assert_eq!(stopped.decision, Decision::Hold(Cause::Rejected));
    let held = stopped.change;
    for measure in [false, true] {
        read.measure = measure;
        let replay = decide(&released(&held, at(1)), &read, &heard());
        assert_eq!(replay.decision, Decision::ReplayJudgement(crate::Replay::Rejected { head: HEAD }));
        let State::Held { was, hold } = replay.change.state else { panic!("replayed rejection") };
        assert_eq!(hold.cause, Cause::Rejected);
        assert_eq!(*was, State::Gating { head: HEAD, asked: Box::new([9]) });
        assert!(hold.judged.is_none());
        assert!(hold.words.is_empty());
    }
    read.gates[0].status = Status::Passed;
    let read_only = decide(&held, &read, &heard());
    assert_eq!(read_only.decision, Decision::None);
    assert_eq!(read_only.change, held, "even a fresh green forge read and a new answer don't release it");
    let lifted = decide(&released(&held, at(1)), &read, &heard());
    assert_eq!(lifted.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    assert!(matches!(decide(&lifted.change, &read, &heard()).change.state, State::Queued { head: HEAD, .. }));
}

#[test]
fn a_released_repairs_hold_asks_the_next_repair_and_counts_it_anew() {
    let mut held = change(State::Held {
        was: Box::new(State::Gating { head: HEAD, asked: Box::new([9]) }),
        hold: crate::Hold::new(Cause::Repairs, at(3)),
    });
    held.gates = Box::new([Gate {
        number: 9,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    held.repairs = LIMITS.repairs;
    let failed = Facts {
        gates: Box::new([GateReport { number: 9, head: HEAD, status: Status::Failed, revision: 0 }]),
        ..facts()
    };
    let still = decide(&held, &failed, &heard());
    assert_eq!(still.decision, Decision::None, "the spent allowance keeps it held until released");
    let lifted = decide(&released(&held, at(10)), &failed, &heard());
    assert_eq!(lifted.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    let asked = decide(&lifted.change, &failed, &heard());
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Repair(Repair::Gate(9))));
    assert_eq!(asked.change.repairs, 1, "the release counts its repairs anew");
}
