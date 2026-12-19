//! Which waiting units a free train takes, as the recorded ways' shares bound them.
use super::*;
use crate::change_way::{ChangeShare, ChangeWay};
use crate::forming::WaitingUnit;
use crate::tests::landing_routes::{landing_fixture, landing_fixture_with};
use crate::tests::standing::way::policy;
use skein_lib::List;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;

const FIRST: u64 = fixtures::CHANGE;
const A: u64 = FIRST;
const B: u64 = FIRST + 1;
const C: u64 = FIRST + 2;

/// A recorded way's share.
#[derive(Clone, Copy)]
struct Share {
    alone: bool,
    with: Option<&'static [&'static [u8]]>,
    at_most: Option<u16>,
}

const OPEN: Share = Share { alone: false, with: None, at_most: None };
const fn at_most(count: u16) -> Share {
    Share { alone: false, with: None, at_most: Some(count) }
}
const ALONE: Share = Share { alone: true, with: None, at_most: None };

fn recorded(name: &[u8], share: Share) -> ChangeWay {
    let mut with = None;
    if let Some(names) = share.with {
        let mut kept = List::with_capacity(4);
        for name in names {
            kept.push(Box::from(*name)).expect("few names");
        }
        with = Some(kept.into_boxed());
    }
    let mut way = policy();
    way.way = Some(Box::from(name));
    way.share = Some(ChangeShare { alone: share.alone, with, at_most: share.at_most, combine: None });
    way
}

/// One ready turn change for each share, each its own unit, on a project whose batch is `batch`.
fn units_of(batch: u16, shares: [Option<Share>; 3]) -> (Domain, List<WaitingUnit>) {
    let limits = Limits { landing_members: 4, ..LIMITS };
    let mut d = landing_fixture_with(domain_with_limits(&limits));
    assert!(d.project_batch(5, batch));
    let mut units = List::with_capacity(3);
    for ((share, name), task) in shares.iter().zip([b"x", b"y", b"z"]).zip([A, B, C]) {
        let mut row = d.change(FIRST).unwrap().clone();
        row.task = task;
        row.change.task = task;
        row.base = b"main".as_slice().into();
        row.pull = Some(task);
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        row.change.ready_since = Some(env().wall);
        row.way_policy = match share {
            Some(share) => Some(Box::new(recorded(name, *share))),
            None => None,
        };
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        units.push(WaitingUnit { task, changes: Box::new([task]), refused: false }).expect("three units");
    }
    (d, units)
}

struct Case {
    name: &'static str,
    batch: u16,
    shares: [Option<Share>; 3],
    /// The changes of each turn formed, one after another.
    turns: &'static [&'static [u64]],
}

#[test]
fn a_ways_share_splits_ready_changes_across_the_turns_it_forms() {
    const ONLY_X: Share = Share { alone: false, with: Some(&[b"x"]), at_most: None };
    let cases = [
        Case { name: "no share fills the batch", batch: 3, shares: [None, None, None], turns: &[&[A, B, C]] },
        Case {
            name: "a share without a bound fills the batch",
            batch: 3,
            shares: [Some(OPEN), Some(OPEN), Some(OPEN)],
            turns: &[&[A, B, C]],
        },
        Case {
            name: "at most two leaves the third for the next turn",
            batch: 3,
            shares: [Some(at_most(2)), Some(at_most(2)), Some(at_most(2))],
            turns: &[&[A, B], &[C]],
        },
        Case {
            name: "one change's own bound holds the others back",
            batch: 3,
            shares: [None, Some(at_most(2)), None],
            turns: &[&[A, B], &[C]],
        },
        Case {
            name: "at most one lands every change alone",
            batch: 3,
            shares: [Some(at_most(1)), Some(at_most(1)), Some(at_most(1))],
            turns: &[&[A], &[B], &[C]],
        },
        Case {
            name: "alone keeps the first change from sharing",
            batch: 3,
            shares: [Some(ALONE), None, None],
            turns: &[&[A], &[B, C]],
        },
        Case {
            name: "alone keeps a joining change out",
            batch: 3,
            shares: [None, Some(ALONE), None],
            turns: &[&[A], &[B], &[C]],
        },
        Case {
            name: "the batch still bounds a roomy share",
            batch: 2,
            shares: [Some(at_most(3)), Some(at_most(3)), Some(at_most(3))],
            turns: &[&[A, B], &[C]],
        },
        Case {
            name: "a change that names its partners keeps out one that has no way",
            batch: 3,
            shares: [Some(ONLY_X), None, None],
            turns: &[&[A], &[B, C]],
        },
    ];
    for case in cases {
        let (d, units) = units_of(case.batch, case.shares);
        let mut waiting = units;
        let mut turn_number = 0;
        while !waiting.is_empty() {
            let take = d.select_waiting(REPO, b"main", waiting.as_slice()).take;
            let mut formed = List::with_capacity(3);
            let mut left = List::with_capacity(3);
            for (index, unit) in waiting.iter().enumerate() {
                if take.contains(&u32::try_from(index).expect("three units")) {
                    formed.push(unit.task).expect("three changes");
                } else {
                    left.push(unit.clone()).expect("three units");
                }
            }
            assert_eq!(Some(&formed.as_slice()), case.turns.get(turn_number), "{}: turn {turn_number}", case.name);
            waiting = left;
            turn_number += 1;
        }
        assert_eq!(turn_number, case.turns.len(), "{}: turns formed", case.name);
    }
}

struct GateCase {
    name: &'static str,
    /// The gates the project configures.
    configured: &'static [&'static [u8]],
    /// The change's base, and the gates its member carries.
    base: &'static [u8],
    carried: usize,
}

#[test]
fn a_member_carries_its_repositorys_gates_only_onto_the_landing_branch() {
    let gate = |name: &[u8]| landing::Gate {
        name: Box::from(name),
        workflow: Box::from(b"gate.yml".as_slice()),
        ignored: Box::new([]),
        blocking: true,
        base: false,
        report: None,
    };
    let cases = [
        GateCase {
            name: "the landing branch takes every gate",
            configured: &[b"one", b"two"],
            base: b"main",
            carried: 2,
        },
        GateCase {
            name: "a goal's branch takes none",
            configured: &[b"one", b"two"],
            base: b"temper/5/g9",
            carried: 0,
        },
        GateCase { name: "another branch takes none", configured: &[b"one"], base: b"other", carried: 0 },
        GateCase { name: "a repository without gates has none to carry", configured: &[], base: b"main", carried: 0 },
    ];
    for GateCase { name, configured: names, base, carried } in cases {
        let mut d = landing_fixture();
        let after = d.after_landing(5).expect("project");
        let mut configured = List::with_capacity(2);
        for name in names {
            configured.push(gate(name)).expect("two gates");
        }
        let gates =
            Box::new([RepositoryGates { repository: REPO, gates: configured.into_boxed(), tiers: Box::new([]) }]);
        assert!(d.project_landing(5, change::Way::Queue, gates, landing::Project::DEFAULT, after));
        let mut row = d.change(FIRST).unwrap().clone();
        row.base = base.into();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        let member = d.forming_member(FIRST, LIMITS.gates).expect("registered change");
        assert_eq!(member.gates.len(), carried, "{name}");
        for gate in &member.gates {
            assert_eq!(gate.proof, landing::Proof::Unkeyed, "{name}");
        }
    }
}
