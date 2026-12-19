//! Blocking judgement at a round's prefix: which verdicts count there.
use super::*;
use temper_engine_domain_forge_change as change;

const GATE: u64 = 9;
const EARLIER: [u8; 32] = [5; 32];
const PREFIX: [u8; 32] = [6; 32];
const OLD_PREFIX: [u8; 32] = [7; 32];

#[derive(Clone, Copy)]
enum At {
    Head,
    Earlier,
    Prefix,
    OldPrefix,
}

struct Row {
    name: &'static str,
    kind: change::GateKind,
    freshness: change::Freshness,
    settled: bool,
    judging: bool,
    at: At,
    reported: change::Status,
    expected: change::Status,
}

fn row(name: &'static str, kind: change::GateKind, freshness: change::Freshness, at: At) -> Row {
    Row {
        name,
        kind,
        freshness,
        settled: false,
        judging: false,
        at,
        reported: change::Status::Passed,
        expected: change::Status::Unknown,
    }
}

fn status(row: &Row) -> change::Status {
    let gate = change::Gate { number: GATE, kind: row.kind, blocking: true, freshness: row.freshness, eager: true };
    let mut change = fixtures::opening_row();
    change.change.gates = Box::new([gate]);
    change.change.clean = Box::new([EARLIER]);
    let head = match row.at {
        At::Head => fixtures::HEAD,
        At::Earlier => EARLIER,
        At::Prefix => PREFIX,
        At::OldPrefix => OLD_PREFIX,
    };
    change.verdicts = Box::new([change::GateReport { revision: 0, number: GATE, head, status: row.reported }]);
    let mut member = member_landing_row(61, Box::new([])).landing.members[0].clone();
    member.head = Some(fixtures::HEAD);
    member.candidate = Some(PREFIX);
    member.settled = if row.settled {
        Some(policy::Settlement { earlier: false, count: 1, files: Box::new([]), cut: false })
    } else {
        None
    };
    landing::prefix_gate_status(&change, &member, PREFIX, gate, row.judging)
}

#[test]
fn a_verdict_counts_at_a_prefix_by_its_freshness_settlement_and_judging() {
    use change::{
        Freshness::{Clean, Exact},
        GateKind::{Agent, Check},
        Status::{Failed, Passed, Pending},
    };
    let rows = [
        // A clean review at the member's head carries to an unsettled prefix with no ask.
        Row { expected: Passed, ..row("clean at the head, unsettled", Agent, Clean, At::Head) },
        // A clean review carried through a clean update counts at the prefix too.
        Row { expected: Passed, ..row("clean at an earlier clean head", Agent, Clean, At::Earlier) },
        // A settled prefix is a new tree: its clean review is asked there, not carried.
        Row { settled: true, ..row("clean at the head, settled", Agent, Clean, At::Head) },
        Row { settled: true, ..row("clean at an earlier head, settled", Agent, Clean, At::Earlier) },
        Row {
            settled: true,
            judging: true,
            expected: Passed,
            ..row("settled, reviewed at the prefix", Agent, Clean, At::Prefix)
        },
        Row { settled: true, ..row("settled, reviewed at the prefix, not yet judging", Agent, Clean, At::Prefix) },
        Row {
            settled: true,
            judging: true,
            reported: Pending,
            expected: Pending,
            ..row("settled, review running", Agent, Clean, At::Prefix)
        },
        // Exact reviews and checks are only read while the round judges, and only at the prefix.
        Row { ..row("exact at the head", Agent, Exact, At::Head) },
        Row { ..row("exact at the prefix, not yet judging", Agent, Exact, At::Prefix) },
        Row { judging: true, expected: Passed, ..row("exact at the prefix", Agent, Exact, At::Prefix) },
        Row { judging: true, ..row("exact at the head while judging", Agent, Exact, At::Head) },
        Row { judging: true, ..row("exact of an earlier round's prefix", Agent, Exact, At::OldPrefix) },
        Row { ..row("check at the prefix, not yet judging", Check, Clean, At::Prefix) },
        Row { judging: true, expected: Passed, ..row("check at the prefix", Check, Clean, At::Prefix) },
        Row { judging: true, ..row("check at the head", Check, Clean, At::Head) },
        // A refusal at the prefix is the member's to repair.
        Row {
            judging: true,
            reported: Failed,
            expected: Failed,
            ..row("exact refused at the prefix", Agent, Exact, At::Prefix)
        },
        Row { reported: Failed, expected: Failed, ..row("clean refused at the head", Agent, Clean, At::Head) },
    ];
    for row in rows {
        assert_eq!(status(&row), row.expected, "{}", row.name);
    }
}

#[test]
fn a_review_reads_the_round_pull_while_judging_and_the_changes_own_pull_otherwise() {
    const OWN_PULL: u64 = 1;
    const ROUND_PULL: u64 = 2;
    let mut row = fixtures::opening_row();
    row.pull = Some(OWN_PULL);
    row.change.last_head = Some(fixtures::HEAD);
    let target = change::Judgement {
        rule_paths: None,
        landing: 61,
        round: 1,
        pull: ROUND_PULL,
        branch: b"temper/1/l61".as_slice().into(),
        base: b"main".as_slice().into(),
        prefix: PREFIX,
    };
    let judging = change::State::Judging {
        head: fixtures::HEAD,
        ready_since: Wall::from_nanos(1),
        target: target.clone(),
        asked: Box::new([GATE]),
    };
    let repairing = change::State::Repairing { requested: true, why: change::Repair::Gate(GATE) };
    for (state, expected) in [(judging, (ROUND_PULL, PREFIX)), (repairing, (OWN_PULL, fixtures::HEAD))] {
        row.change.state = state;
        let (pull, _, _, head) = row.review_target().expect("a review target");
        assert_eq!((pull, head), expected, "{:?}", row.change.state);
    }
    row.change.state = change::State::Judging {
        head: fixtures::HEAD,
        ready_since: Wall::from_nanos(1),
        target,
        asked: Box::new([GATE]),
    };
    let (_, branch, base, _) = row.review_target().expect("a review target");
    assert_eq!((branch, base), (b"temper/1/l61".as_slice(), b"main".as_slice()), "the prefix's own branch and base");
}
