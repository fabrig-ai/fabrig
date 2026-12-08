//! Ordinary decisions consume completion, not the verdict at an earlier head.
use super::*;
use crate::{CappedReview, ReviewEvidence};

const NAMED: u64 = 0x1_0000_0000;
const REV: u64 = 11;
const LAST_ROUND: u32 = 1;

fn reviewed(state: State, evidence: ReviewEvidence) -> Change {
    let mut c = change(state);
    c.gates = Box::new([Gate {
        number: NAMED,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    c.capped_reviews =
        Box::new([CappedReview { number: NAMED, max_verdicts: LAST_ROUND, spent: LAST_ROUND, evidence }]);
    c
}

#[test]
fn a_final_repair_without_a_current_obligation_does_not_finish() {
    let c = reviewed(
        State::Repairing { requested: true, why: Repair::Gate(NAMED) },
        ReviewEvidence::Repair { revision: REV, head: HEAD },
    );
    let next_rev = REV + 1;
    let f = Facts { branch: Some(NEW), revision: next_rev, verified_review_repair: Some(NAMED), ..facts() };
    let step = decide(&c, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(step.change.last_head, Some(NEW));
    assert_eq!(step.decision, Decision::None);
    assert!(!step.change.review_finished(NAMED, next_rev, NEW));
    assert_eq!(step.change.capped_reviews.first().unwrap().spent, LAST_ROUND);
}

#[test]
fn a_capped_gate_requires_completion_not_an_approval_report() {
    let c = reviewed(State::First { head: HEAD, ready_since: at(0) }, ReviewEvidence::None);
    let f = Facts {
        revision: REV,
        gates: Box::new([GateReport { number: NAMED, head: HEAD, status: Status::Passed, revision: REV }]),
        ..facts()
    };
    assert!(!crate::gates_pass(&c, &f.gates, HEAD, REV));
    let stepped = decide(&c, &f, &heard());
    assert_eq!(stepped.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    assert_eq!(decide(&stepped.change, &f, &heard()).decision, Decision::Hold(Cause::Failed));
}

#[test]
fn a_completed_review_does_not_replace_ci_or_landing_repair_allowances() {
    const LANDING_GATE: u16 = 2;
    let c = reviewed(State::Checking { head: HEAD }, ReviewEvidence::Finished { revision: REV });
    let f = Facts { ci: Ci { head: HEAD, status: Status::Failed }, revision: REV, ..facts() };
    let stepped = decide(&c, &f, &heard());
    assert_eq!(stepped.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    assert_eq!(stepped.change.repairs, 1);
    let green = Facts { branch: Some(NEW), ci: Ci { head: NEW, status: Status::Passed }, revision: REV, ..f };
    let mut c = decide(&stepped.change, &green, &Heard { delegate: Status::Passed, ..heard() }).change;
    assert!(c.review_finished(NAMED, REV, NEW));
    assert!(!c.review_finished(NAMED, REV, HEAD));
    c.way = crate::Way::Turn;
    c.state = State::Ready { head: NEW, ready_since: at(0) };
    let landing = Facts {
        ask: Some(handed(crate::Ask::Repair { gate: LANDING_GATE, candidate: NEW, below: None, settled: None })),
        ..green
    };
    let stepped = decide(&c, &landing, &heard());
    assert_eq!(
        stepped.decision,
        Decision::Delegate(Delegate::Repair(Repair::LandingAt {
            gate: LANDING_GATE,
            candidate: NEW,
            below: None,
            settled: None
        }))
    );
    assert_eq!(stepped.change.repairs, LIMITS.repairs);
    let after_repair = Facts { branch: Some(MERGE), ask: None, ..landing.clone() };
    let report = Heard { delegate: Status::Passed, ..heard() };
    let mut c = decide(&stepped.change, &after_repair, &report).change;
    assert!(c.review_finished(NAMED, REV, MERGE));
    c.state = State::Ready { head: MERGE, ready_since: at(0) };
    let held = decide(&c, &Facts { branch: Some(MERGE), ..landing }, &heard());
    assert_eq!(held.decision, Decision::Hold(Cause::Repairs));
    assert!(held.change.review_finished(NAMED, REV, MERGE));
    assert_eq!(held.change.capped_reviews.first().unwrap().spent, LAST_ROUND);
}
