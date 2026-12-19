//! Proof intervals and their round transitions, written once beside the step that earns them.
use super::history_records::{change, of, prefix, saved, whats};
use super::*;
use crate::history::{self, Event as HistoryEvent, GateVerdict, RecordedState, What};
use crate::{LandingEntry, LandingFollow, LandingRun, Operation, runs};
use skein_forge::api;
use skein_lib::List;

const TASK: u64 = 61;
const KEY: policy::Key = [7; 32];
const MAIN: api::Commit = fixtures::BASE;
const RUN: u64 = 7;
const ENTRY: u64 = 9;

fn gate() -> policy::Gate {
    policy::Gate {
        name: b"gate".as_slice().into(),
        workflow: b"gate.yml".as_slice().into(),
        ignored: Box::new([]),
        blocking: true,
        base: false,
        report: None,
    }
}

fn key() -> ReceiptKey {
    ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: KEY }
}

fn receipt(run: u64) -> Receipt {
    Receipt {
        passed: true,
        run: ReceiptRun { id: run, number: run.checked_add(1).unwrap(), url: b"https://forge/run".as_slice().into() },
        candidate: prefix(0),
        ended: env().wall,
        base: Some(MAIN),
        jobs: Box::new([]),
        logs: Box::new([]),
        report: ReceiptReport::Unset,
        failures: None,
    }
}

/// A domain with `count` changes and one configured gate, the receipt for its key kept when given.
fn domain_of(count: u16, receipt_of: Option<u64>) -> Domain {
    let mut d = landing_fixture();
    for index in 1..count {
        let mut row = d.changes.get(&fixtures::CHANGE).unwrap().clone();
        row.task = change(index);
        row.change.task = row.task;
        d.changes.insert(row.task, row).unwrap();
    }
    let after = d.after_landing(5).unwrap();
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([RepositoryGates { repository: REPO, gates: Box::new([gate()]), tiers: Box::new([]) }]),
        policy::Project::DEFAULT,
        after
    ));
    if let Some(run) = receipt_of {
        d.landing.receipts.insert(key(), receipt(run)).unwrap();
    }
    d
}

fn passed_top() -> Box<[policy::GateProof]> {
    Box::new([policy::GateProof {
        proof: policy::Proof::Passed { key: KEY },
        posted: policy::Posted::Verdict,
        faults: 0,
    }])
}

/// A round of `count` stacked members above main, each at its prefix, the top's gate passed.
fn stack(count: u16) -> LandingRow {
    let mut row = landing_row(TASK, policy::Phase::Proving);
    row.landing.preparation = 1;
    let mut members = List::uncapped();
    for index in 0..count {
        let mut member = merge_landing_row(false).landing.members[0].clone();
        member.change = change(index);
        member.unit = index;
        member.pull = Some(u64::from(index).checked_add(1).unwrap());
        member.base = Some(MAIN);
        member.round = Some(1);
        member.candidate = Some(prefix(index));
        member.combined = Some(policy::Combine::Merge);
        member.gates = if index.checked_add(1).unwrap() == count { passed_top() } else { Box::new([]) };
        members.push(member).unwrap();
    }
    row.landing.members = members.into_boxed();
    row
}

fn entry(row: &LandingRow, member: u16, operation: Operation) -> LandingEntry {
    LandingEntry {
        preparation: Some(row.landing.preparation),
        base: Some(MAIN),
        entry: ENTRY,
        member,
        gate: 0,
        operation,
        run: None,
    }
}

/// The row follows its top's dispatch, as a restored landing does.
fn following(mut row: LandingRow) -> LandingRow {
    let top = u16::try_from(row.landing.members.len()).unwrap().checked_sub(1).unwrap();
    let follow = LandingFollow {
        entry: entry(&row, top, Operation::Dispatch),
        dispatch: None,
        start: None,
        since: None,
        wall: None,
        try_number: 1,
        failed: false,
        reruns: Box::new([]),
        checks: None,
    };
    row.follows = Some(Box::new([follow]));
    row
}

fn run_at(row: &LandingRow, state: api::RunState) -> (runs::Follow, api::Run) {
    let top = row.landing.members.last().unwrap();
    let candidate = top.candidate.unwrap();
    let run = api::Run {
        id: RUN,
        number: RUN.checked_add(1).unwrap(),
        workflow: b"gate.yml".as_slice().into(),
        commit: candidate,
        event: api::Event::Dispatch,
        actor: 7,
        state,
        conclusion: if state == api::RunState::Completed { Some(api::Conclusion::Success) } else { None },
        url: Box::new([]),
        created: Time::from_nanos(70_000_000_000),
        jobs: Box::new([]),
    };
    let inputs = Box::new([
        api::Input { name: b"temper_commit".as_slice().into(), value: commit_text(&candidate) },
        api::Input { name: b"temper_key".as_slice().into(), value: commit_text(&KEY) },
    ]);
    let mut flight = runs::follow(
        TASK,
        ENTRY,
        Box::new([6; 18]),
        REPO,
        Box::from(b"gate.yml".as_slice()),
        Box::from(b"temper/1/l61".as_slice()),
        candidate,
        inputs,
    );
    flight.run = Some(run.clone());
    (flight, run)
}

/// One observation of the gate's run.
fn observe(
    d: &mut Domain,
    row: &mut LandingRow,
    state: api::RunState,
    verdict: Option<GateVerdict>,
) -> Box<[HistoryEvent]> {
    let (flight, _) = run_at(row, state);
    let mut out = Queue::uncapped();
    landing_proofs::run(d, &env(), row, &flight, verdict, &mut out);
    saved(out)
}

fn proved(d: &mut Domain, row: &LandingRow) -> Box<[HistoryEvent]> {
    let mut out = Queue::uncapped();
    landing_proofs::proved(d, env().wall, row, row, &mut out);
    saved(out)
}

fn made(d: &mut Domain, row: &LandingRow, member: u16, operation: Operation) -> Box<[HistoryEvent]> {
    let mut out = Queue::uncapped();
    landing_proofs::made(d, env().wall, row, entry(row, member, operation), &mut out);
    saved(out)
}

fn searched(d: &mut Domain, old: &LandingRow, row: &LandingRow) -> Box<[HistoryEvent]> {
    let mut out = Queue::uncapped();
    landing_proofs::search(d, env().wall, old, row, &mut out);
    saved(out)
}

fn joined(parts: &[&[HistoryEvent]]) -> Box<[HistoryEvent]> {
    let mut all = List::uncapped();
    for part in parts {
        for event in *part {
            all.push(event.clone()).unwrap();
        }
    }
    all.into_boxed()
}

fn proof_of(run: Option<u64>) -> What {
    What::Proved { proofs: Box::new([history::Proof { gate: 0, run }]) }
}

#[test]
fn a_green_top_records_its_gate_run_proof_turn_and_record_once_each_in_order() {
    let mut d = domain_of(1, Some(RUN));
    let mut row = following(stack(1));
    let member = row.landing.members[0].clone();
    let candidate = member.candidate;
    let run_started = Wall::from_nanos(70_000_000_000);
    // The run is seen running: its interval starts, once.
    let started = observe(&mut d, &mut row, api::RunState::Running, None);
    assert_eq!(whats(&started).as_ref(), [What::Gate { gate: 0, key: KEY }]);
    assert_eq!(started[0].source_at, Some(run_started), "the interval starts when the forge made the run");
    assert!(observe(&mut d, &mut row, api::RunState::Running, None).is_empty(), "the same observation writes nothing");
    // The run completes: its interval ends, once.
    let ended = observe(&mut d, &mut row, api::RunState::Completed, Some(GateVerdict::Passed));
    assert_eq!(whats(&ended).as_ref(), [What::GateEnded { gate: 0, key: KEY, verdict: GateVerdict::Passed }]);
    assert!(
        observe(&mut d, &mut row, api::RunState::Completed, Some(GateVerdict::Passed)).is_empty(),
        "an ended interval stays ended"
    );
    // The proof names the run that earned it, the turn and the record follow.
    let proofs = proved(&mut d, &row);
    assert_eq!(whats(&proofs).as_ref(), [proof_of(Some(RUN))]);
    // The turn is written as its merge settles, before any member is landed.
    let turn = made(&mut d, &row, 0, Operation::Merge);
    assert_eq!(whats(&turn).as_ref(), [What::Turn { members: 1 }]);
    row.landing.members[0].landed = candidate;
    let record = made(&mut d, &row, 0, Operation::Record);
    assert_eq!(whats(&record).as_ref(), [What::Recorded { state: RecordedState::Merged }]);
    for event in &joined(&[&started, &ended]) {
        assert_eq!((event.operation, event.attempt, event.base), (RUN, 1, None));
    }
    for event in &joined(&[&started, &ended, &proofs, &turn, &record]) {
        assert_eq!(event.head, candidate);
        assert_eq!(event.landing, Some(history::InLanding { task: TASK, round: 1, unit: member.unit }));
        assert!(event.source_at.is_none() || matches!(event.what, What::Gate { .. }));
    }
    assert_eq!((proofs[0].base, turn[0].base), (member.base, member.base));
    assert_eq!((record[0].operation, record[0].attempt, record[0].base), (member.pull.unwrap(), 0, None));
}

#[test]
fn a_proof_names_its_run_only_when_this_landings_ended_run_made_the_receipt() {
    let marked = |id: u64, ended: bool| LandingRun { id, attempt: 1, ended, clock: None };
    for (receipt_of, mark, expected) in [
        (Some(RUN), None, None),
        (Some(RUN), Some(marked(RUN, true)), Some(RUN)),
        (Some(RUN), Some(marked(RUN.checked_add(1).unwrap(), true)), None),
        (Some(RUN), Some(marked(RUN, false)), None),
        (None, Some(marked(RUN, true)), None),
    ] {
        let mut d = domain_of(1, receipt_of);
        let mut row = following(stack(1));
        row.follows.as_mut().unwrap()[0].entry.run = mark;
        let rows = proved(&mut d, &row);
        assert_eq!(whats(&rows).as_ref(), [proof_of(expected)], "{mark:?}");
    }
    // A receipt proves a gate with no run of this landing at all, and the turn and record follow it.
    let mut d = domain_of(1, Some(RUN));
    let mut row = stack(1);
    let proof = proved(&mut d, &row);
    let turn = made(&mut d, &row, 0, Operation::Merge);
    row.landing.members[0].landed = row.landing.members[0].candidate;
    let record = made(&mut d, &row, 0, Operation::Record);
    assert_eq!(
        whats(&joined(&[&proof, &turn, &record])).as_ref(),
        [proof_of(None), What::Turn { members: 1 }, What::Recorded { state: RecordedState::Merged }]
    );
}

#[test]
fn a_stack_gets_one_proof_interval_and_turn_per_member_from_the_tops_single_run() {
    let mut d = domain_of(3, Some(RUN));
    let mut row = following(stack(3));
    let top = row.landing.members[2].candidate;
    let started = observe(&mut d, &mut row, api::RunState::Running, None);
    let ended = observe(&mut d, &mut row, api::RunState::Completed, Some(GateVerdict::Passed));
    let proofs = proved(&mut d, &row);
    let turn = made(&mut d, &row, 2, Operation::Merge);
    for member in &mut row.landing.members {
        member.landed = member.candidate;
    }
    let mut records = List::uncapped();
    for index in 0..3 {
        records.push(made(&mut d, &row, index, Operation::Record)).unwrap();
    }
    let records = records.into_boxed();
    for index in 0..3 {
        let member = &row.landing.members[usize::from(index)];
        let got = joined(&[
            &of(&started, change(index)),
            &of(&ended, change(index)),
            &of(&proofs, change(index)),
            &of(&turn, change(index)),
            &records[usize::from(index)],
        ]);
        assert_eq!(got.len(), 5, "{got:?}");
        assert!(matches!(got[0].what, What::Gate { .. }));
        assert!(matches!(got[1].what, What::GateEnded { verdict: GateVerdict::Passed, .. }));
        assert!(matches!(got[2].what, What::Proved { .. }));
        assert_eq!(got[3].what, What::Turn { members: 3 });
        assert_eq!(got[4].what, What::Recorded { state: RecordedState::Merged });
        assert_eq!((got[4].operation, got[4].attempt), (member.pull.unwrap(), 0));
        for event in &got[..4] {
            assert_eq!(event.head, top, "the whole stack is proved at its top");
        }
        for event in &got {
            assert_eq!(event.landing.unwrap().unit, index);
        }
        assert_eq!((got[0].operation, got[1].operation), (RUN, RUN), "one run proves every member");
    }
    assert_eq!(started.len(), 3);
    for rows in &records {
        assert_eq!(rows.len(), 1, "one record per member");
    }
}

#[test]
fn a_later_round_proves_and_turns_above_the_prefix_that_turned_before_it() {
    let mut d = domain_of(3, Some(RUN));
    let mut row = stack(3);
    row.landing.preparation = 2;
    // The first member turned in round one at its prefix; the second left; the third is stacked again above it.
    row.landing.members[0].landed = Some(prefix(0));
    row.landing.members[1].left = Some(policy::Leave::Blamed { gate: 0, run: 9, red: prefix(1), green: prefix(0) });
    let above = [30; 32];
    row.landing.members[2].base = Some(prefix(0));
    row.landing.members[2].round = Some(2);
    row.landing.members[2].candidate = Some(above);
    let proof = proved(&mut d, &row);
    let turn = made(&mut d, &row, 2, Operation::Merge);
    let rows = joined(&[&proof, &turn]);
    assert!(of(&rows, change(0)).is_empty(), "the turned member is not in round two: {rows:?}");
    assert!(of(&rows, change(1)).is_empty());
    let third = of(&rows, change(2));
    assert!(matches!(third[0].what, What::Proved { .. }));
    assert_eq!(third[1].what, What::Turn { members: 1 });
    for event in &third {
        assert_eq!((event.base, event.head), (Some(prefix(0)), Some(above)));
        assert_eq!((event.landing.unwrap().round, event.attempt), (2, 2));
    }
}

#[test]
fn a_red_round_writes_its_search_probes_and_boundary_for_every_member_once() {
    let mut d = domain_of(3, Some(RUN));
    let searching = |green: u16, red: u16| {
        let mut row = stack(3);
        row.landing.round.search = Some(policy::Search { green, red, tests: policy::SearchTests::Whole });
        row
    };
    let sequence = [stack(3), searching(0, 3), searching(1, 3), searching(1, 2)];
    let mut written = List::uncapped();
    for pair in sequence.windows(2) {
        written.push(searched(&mut d, &pair[0], &pair[1])).unwrap();
    }
    let rows = {
        let steps = written.into_boxed();
        joined(&[&steps[0], &steps[1], &steps[2]])
    };
    // A step that does not change the search, or changes the round, writes nothing.
    assert!(searched(&mut d, &sequence[3], &sequence[3]).is_empty());
    let mut next_round = sequence[3].clone();
    next_round.landing.preparation = 2;
    assert!(searched(&mut d, &sequence[3], &next_round).is_empty());
    for index in 0..3 {
        let got = of(&rows, change(index));
        assert_eq!(
            whats(&got).as_ref(),
            [
                What::Search,
                What::Probe,
                What::ProbeEnded { green: true },
                What::Probe,
                What::ProbeEnded { green: false },
                What::Searched { green: Some(prefix(0)), red: prefix(1), blamed: 1 },
            ],
            "change {}",
            change(index)
        );
        assert_eq!(got[0].head, Some(prefix(2)), "the search starts from the red top");
        assert_eq!(got[1].head, Some(prefix(0)));
        assert_eq!(got[2].head, got[1].head);
        assert_eq!(got[3].head, Some(prefix(1)));
        assert_eq!(got[4].head, got[3].head);
        assert_eq!(got[5].head, None);
        for event in &got {
            assert_eq!(event.landing, Some(history::InLanding { task: TASK, round: 1, unit: index }));
        }
        assert_eq!((got[1].operation, got[1].attempt), (1, 0), "a probe is named by its round");
    }
    // The green prefix then proves and turns alone, in the round the search ran in.
    let mut green = sequence[3].clone();
    green.landing.members[0].gates = passed_top();
    let proof = proved(&mut d, &green);
    let turn = made(&mut d, &green, 0, Operation::Merge);
    let turned = joined(&[&proof, &turn]);
    let first = of(&turned, change(0));
    assert_eq!(first.len(), 2, "{turned:?}");
    assert!(matches!(first[0].what, What::Proved { .. }));
    assert_eq!(first[1].what, What::Turn { members: 1 });
    for event in &first {
        assert_eq!((event.head, event.landing.unwrap().round), (Some(prefix(0)), 1));
    }
    assert!(of(&turned, change(1)).is_empty() && of(&turned, change(2)).is_empty(), "{turned:?}");
}

#[test]
fn a_probe_run_writes_its_interval_at_its_prefix_to_every_member_of_the_round() {
    let mut d = domain_of(3, None);
    let mut row = stack(3);
    row.landing.round.search = Some(policy::Search { green: 0, red: 3, tests: policy::SearchTests::Whole });
    row = following(row);
    // The probe is the first member's prefix, not the top.
    row.follows.as_mut().unwrap()[0].entry.member = 0;
    let (mut flight, run) = run_at(&row, api::RunState::Running);
    flight.commit = prefix(0);
    flight.run.as_mut().unwrap().commit = prefix(0);
    flight.inputs = Box::new([api::Input { name: b"temper_key".as_slice().into(), value: commit_text(&KEY) }]);
    let mut out = Queue::uncapped();
    landing_proofs::run(&mut d, &env(), &mut row, &flight, None, &mut out);
    let started = saved(out);
    let mut out = Queue::uncapped();
    flight.run.as_mut().unwrap().state = api::RunState::Completed;
    landing_proofs::run(&mut d, &env(), &mut row, &flight, Some(GateVerdict::Failed), &mut out);
    let ended = saved(out);
    for index in 0..3 {
        let got = joined(&[&of(&started, change(index)), &of(&ended, change(index))]);
        assert_eq!(
            whats(&got).as_ref(),
            [What::Gate { gate: 0, key: KEY }, What::GateEnded { gate: 0, key: KEY, verdict: GateVerdict::Failed }]
        );
        for event in &got {
            assert_eq!((event.head, event.operation), (Some(prefix(0)), run.id));
        }
    }
}
