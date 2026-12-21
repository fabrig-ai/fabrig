//! Procedure cells, queue order and landing-rule agreement.
mod amended_review;
mod clock;
mod drift;
mod judging;
use crate::{
    Cause, Change, Ci, Clock, Decision, Delegate, Early, Effect, EffectResult, Execution, Facts, Freshness, Gate,
    GateFailure, GateKind, GateReport, Heard, Limits, Pending, PendingKind, Pull, QUESTIONS_OPEN, Questions, Reading,
    Ready, Repair, Route, StartedFrom, State, Status, first, step,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

const HEAD: [u8; 32] = [1; 32];
pub(super) const BASE: [u8; 32] = [2; 32];
const NEW: [u8; 32] = [3; 32];
const MERGE: [u8; 32] = [4; 32];
pub(super) const LIMITS: Limits = Limits {
    reruns: 1,
    repairs: 2,
    resolutions: 2,
    updates: 3,
    questions: 4,
    tasks: 6,
    stall: Duration::from_secs(30),
    unknown_grace: Duration::from_secs(30),
    runner_wait: Duration::from_secs(240),
    gates: 4,
    clean_heads: 4,
};
pub(super) fn at(seconds: u64) -> Wall {
    Wall::from_nanos(seconds.saturating_mul(1_000_000_000))
}
pub(super) fn change(state: State) -> Change {
    Change {
        ended_held: None,
        early: Early::None,
        way: crate::Way::Queue,
        task: 7,
        state,
        gates: Box::new([]),
        clean: Box::new([]),
        gate_failures: Box::new([]),
        capped_reviews: Box::new([]),
        released_resolution: false,
        released: None,
        repairs: 0,
        resolutions: 0,
        updates: 0,
        stale: None,
        since: at(0),
        ready_since: None,
        owns_turn: false,
        last_head: Some(HEAD),
        last_checked: None,
        last_checked_by: None,
        clock: None,
    }
}
fn handed(ask: crate::Ask) -> crate::Handed {
    crate::Handed { number: 17, landing: 8, round: 1, ask }
}
fn released(change: &Change, now: Wall) -> Change {
    crate::release(change, crate::ReleaseTrigger::Task { owes_readback: false, close: false }, None, None, now)
        .expect("task release")
        .change
}

pub(super) fn facts() -> Facts {
    Facts {
        direct: false,
        land: None,
        land_upstream: None,
        budgets: jig_domain_contract::settings::Budgets::On,
        copy_holder: None,
        copy_repair: None,
        settled_prefix: None,
        failed_checks: 0,
        release_blocked: false,
        produced_nothing: None,
        revision: 0,
        verified_review_repair: None,
        taken: None,
        fault: crate::Fault::Change,
        rerun: false,
        regate: false,
        measure: false,
        semantic_recheck: false,
        recheck: crate::Recheck::None,
        repair_head: None,
        source_head: None,
        pending: Box::new([]),
        ask: None,
        landing: None,
        branch: Some(HEAD),
        titled: true,
        expected_base: BASE,
        pull: Pull::Open { head: HEAD },
        ci: Ci { head: HEAD, status: Status::Passed },
        execution: None,
        execution_outage: Duration::ZERO,
        base_ci: Ci { head: BASE, status: Status::Passed },
        base_tip: BASE,
        base_read: BASE,
        contains_base: Status::Passed,
        contains_head: Status::Unknown,
        temper_dir: crate::TemperDir::Uncovered,
        merge_job: false,
        delegate: None,
        catch_up: None,
        follows: false,
        close: false,
        written: false,
        close_tips: None,
        close_at: None,
        contains_catch_up: Status::Pending,
        updates: true,
        mergeable: Status::Passed,
        gates: Box::new([]),
        live_gate: None,
        writer_taken: false,
        requester_branch: false,
        drift: None,
        behind: None,
        update_head: true,
        first: false,
        may_merge: true,
        queue_repair_active: false,
        kept: false,
        asking: false,
        settling: None,
        verification: crate::Verification::Unfollowed,
        verification_bound: Duration::from_secs(7200),
        red_until: None,
        wait: crate::Wait::Cleared,
    }
}
pub(super) fn heard() -> Heard {
    Heard {
        review_request: None,
        closer_waiting: false,
        start_conflict: None,
        lacking: None,
        spend: None,
        delegate: Status::Pending,
        delegate_running: false,
        flake: false,
        no_test: false,
        delegate_live: false,
        effect: EffectResult::None,
        released: false,
        cancelled: false,
    }
}
fn decide(change: &Change, facts: &Facts, heard: &Heard) -> crate::Stepped {
    step(change, facts, heard, at(1), &LIMITS)
}

fn reading(execution: Execution) -> Reading {
    Reading { execution, run: 7, attempt: 1 }
}

#[test]
fn a_direct_first_delegates_landing_without_updating_or_waiting_on_mergeability() {
    let mut row = change(State::First { head: HEAD, ready_since: at(0) });
    row.owns_turn = true;
    let now = at(100);
    let statuses = [Status::Passed, Status::Failed, Status::Pending, Status::Unknown];
    let landing = Change { state: State::Landing { head: HEAD }, since: now, ..row.clone() };
    for contains_base in statuses {
        for mergeable in statuses {
            let f = Facts { direct: true, contains_base, mergeable, base_tip: NEW, ..facts() };
            let stepped = step(&row, &f, &heard(), now, &LIMITS);
            let case = (contains_base, mergeable);
            assert_eq!(stepped.decision, Decision::Delegate(Delegate::Land { tip: NEW, upstream: None }), "{case:?}");
            assert_eq!(stepped.change, landing, "{case:?}");
        }
    }
}

/// A direct change in its landing goes on by what its land job answered: a stale or lost answer takes it back
/// to its turn without giving the turn up, a failure holds it and frees the turn, and a conflict is resolved.
#[test]
fn a_direct_landing_goes_on_by_the_answer_of_its_land_job() {
    let mut row = change(State::Landing { head: HEAD });
    row.owns_turn = true;
    let now = at(100);
    let first = State::First { head: HEAD, ready_since: row.ready_since.unwrap_or(now) };
    for (land, kept_turn) in [(crate::DirectLand::Stale, true), (crate::DirectLand::Lost, true)] {
        let f = Facts { direct: true, land: Some(land), base_tip: NEW, ..facts() };
        let stepped = step(&row, &f, &heard(), now, &LIMITS);
        assert_eq!(stepped.change.state, first, "{land:?}");
        assert_eq!(stepped.change.owns_turn, kept_turn, "{land:?}");
        assert_eq!((stepped.change.updates, stepped.change.resolutions, stepped.change.repairs), (0, 0, 0));
        assert_eq!(stepped.decision, Decision::Wait { until: Some(now) }, "{land:?}");
    }
    let failed = Facts { direct: true, land: Some(crate::DirectLand::Failed), ..facts() };
    let stepped = step(&row, &failed, &heard(), now, &LIMITS);
    assert_eq!(stepped.decision, Decision::Hold(Cause::Failed));
    assert!(!stepped.change.owns_turn, "a failed land frees the turn");
    for land in [None, Some(crate::DirectLand::Landed { commit: NEW, tip: BASE, merged: None })] {
        let waiting = Facts { direct: true, land, ..facts() };
        let stepped = step(&row, &waiting, &heard(), now, &LIMITS);
        assert_eq!(stepped.change.state, row.state, "{land:?}");
        assert_eq!(stepped.decision, Decision::Wait { until: None }, "{land:?}");
    }
}

#[test]
fn only_ci_failure_at_the_change_head_is_a_ci_repair() {
    assert!(Repair::Ci.ci());
    assert!(Repair::Semantic.ci());
    assert!(!Repair::Gate(9).ci());
    assert!(!Repair::Review { head: HEAD }.ci());
    assert!(!Repair::Landing { gate: 3 }.ci());
    assert!(!Repair::LandingAt { gate: 3, candidate: HEAD, settled: None, below: None }.ci());
}

#[test]
fn blocking_gate_reports_require_a_valid_pass_and_ignore_nonblocking_gates() {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([1]) });
    c.gates = Box::new([
        Gate { number: 1, kind: GateKind::Agent, blocking: true, freshness: Freshness::Exact, eager: false },
        Gate { number: 2, kind: GateKind::Agent, blocking: false, freshness: Freshness::Exact, eager: false },
    ]);
    let mut f = facts();
    for (freshness, clean, report_head, status, expected) in [
        (Freshness::Exact, false, HEAD, Status::Passed, true),
        (Freshness::Exact, true, BASE, Status::Passed, false),
        (Freshness::Clean, true, BASE, Status::Passed, true),
        (Freshness::Clean, false, BASE, Status::Passed, false),
        (Freshness::Exact, false, HEAD, Status::Pending, false),
        (Freshness::Exact, false, HEAD, Status::Failed, false),
        (Freshness::Exact, false, HEAD, Status::Unknown, false),
    ] {
        c.gates.first_mut().unwrap().freshness = freshness;
        c.clean = if clean { Box::new([BASE]) } else { Box::new([]) };
        f.gates = Box::new([
            GateReport { revision: 0, number: 1, head: report_head, status },
            GateReport { revision: 0, number: 2, head: HEAD, status: Status::Failed },
        ]);
        assert_eq!(crate::gates_pass(&c, &f.gates, HEAD, f.revision), expected, "{freshness:?} {clean} {status:?}");
        assert_eq!(crate::domain::blocking_gates_pass(&c, &f, HEAD), expected);
    }
    c.gates.get_mut(1).unwrap().blocking = true;
    f.gates = Box::new([
        GateReport { revision: 0, number: 1, head: HEAD, status: Status::Passed },
        GateReport { revision: 0, number: 2, head: HEAD, status: Status::Failed },
    ]);
    assert!(!crate::gates_pass(&c, &f.gates, HEAD, f.revision), "every blocking gate must pass");
    assert!(!crate::domain::blocking_gates_pass(&c, &f, HEAD));
    f.gates.get_mut(1).unwrap().status = Status::Passed;
    assert!(crate::gates_pass(&c, &f.gates, HEAD, f.revision));
    assert!(crate::domain::blocking_gates_pass(&c, &f, HEAD));
    f.gates = Box::new([]);
    assert!(!crate::gates_pass(&c, &f.gates, HEAD, f.revision), "an absent verdict is unknown");
    c.gates = Box::new([]);
    assert!(crate::gates_pass(&c, &f.gates, HEAD, f.revision), "no blocking gates need a verdict");
}

#[test]
fn checking_counts_running_not_the_queue_and_polls_keep_its_clock() {
    let mut c = change(State::Checking { head: HEAD });
    c.owns_turn = true;
    let mut f = facts();
    f.ci.status = Status::Pending;
    f.execution = Some(reading(Execution::Waiting));
    for seconds in (0..=120).step_by(10) {
        let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(240)) });
        assert!(next.change.owns_turn);
        c = next.change;
    }
    f.execution = Some(reading(Execution::Running));
    for seconds in [130, 140, 150, 159] {
        let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(160)) });
        assert!(next.change.owns_turn);
        assert_eq!(next.change.since, at(0));
        c = next.change;
    }
    let passed = Facts { ci: Ci { head: HEAD, status: Status::Passed }, ..f.clone() };
    let done = step(&c, &passed, &heard(), at(160), &LIMITS);
    assert_eq!(done.decision, Decision::None);
    assert_eq!(done.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    let stalled = step(&c, &f, &heard(), at(160), &LIMITS);
    assert_eq!(stalled.decision, Decision::Hold(Cause::Stalled));
    assert!(!stalled.change.owns_turn);
}

#[test]
fn checking_reruns_releases_and_heads_start_fresh_clocks() {
    let mut f = facts();
    f.ci.status = Status::Pending;
    f.execution = Some(reading(Execution::Running));
    let c = step(&change(State::Checking { head: HEAD }), &f, &heard(), at(0), &LIMITS).change;
    let c = step(&c, &f, &heard(), at(20), &LIMITS).change;
    for (since, head, run, attempt) in
        [(at(0), HEAD, 8, 1), (at(0), HEAD, 7, 2), (at(25), HEAD, 7, 1), (at(0), NEW, 7, 1)]
    {
        let mut c = c.clone();
        c.since = since;
        c.state = State::Checking { head };
        f.branch = Some(head);
        f.pull = Pull::Open { head };
        f.ci.head = head;
        f.execution = Some(Reading { execution: Execution::Running, run, attempt });
        for seconds in [25, 54] {
            let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
            assert_eq!(next.decision, Decision::Wait { until: Some(at(55)) });
            c = next.change;
        }
        assert_eq!(step(&c, &f, &heard(), at(55), &LIMITS).decision, Decision::Hold(Cause::Stalled));
    }
}

#[test]
fn checking_mixed_jobs_charge_intervals_to_the_earlier_reading() {
    let mut c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.ci.status = Status::Pending;
    for (seconds, execution, due) in [
        (0, Execution::Running, 30),
        (10, Execution::Waiting, 250),
        (50, Execution::Running, 70),
        (60, Execution::Unknown, 100),
        (99, Execution::Unknown, 100),
    ] {
        f.execution = Some(reading(execution));
        let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(due)) });
        c = next.change;
    }
    assert_eq!(step(&c, &f, &heard(), at(100), &LIMITS).decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn checking_unknown_execution_uses_the_grace_then_the_stall() {
    let mut c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.ci.status = Status::Unknown;
    f.execution = Some(reading(Execution::Unknown));
    for seconds in [0, 30, 50, 59] {
        let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(60)) });
        c = next.change;
    }
    assert_eq!(step(&c, &f, &heard(), at(60), &LIMITS).decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn checking_waiting_for_a_runner_has_its_own_bound() {
    let mut c = change(State::Checking { head: HEAD });
    c.owns_turn = true;
    let mut f = facts();
    f.ci.status = Status::Pending;
    f.execution = Some(reading(Execution::Waiting));
    for seconds in [0, 30, 120, 239] {
        let next = step(&c, &f, &heard(), at(seconds), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(240)) });
        assert!(next.change.owns_turn);
        c = next.change;
    }
    let stalled = step(&c, &f, &heard(), at(240), &LIMITS);
    assert_eq!(stalled.decision, Decision::Hold(Cause::Stalled));
    assert!(!stalled.change.owns_turn);
}

#[test]
fn checking_settles_until_the_earlier_window_or_clock_bound() {
    let mut c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.ci.status = Status::Pending;
    f.execution = Some(reading(Execution::Running));
    f.settling = Some(at(20));
    let next = step(&c, &f, &heard(), at(0), &LIMITS);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(20)) });
    c = next.change;
    let next = step(&c, &f, &heard(), at(20), &LIMITS);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    c = next.change;
    f.settling = Some(at(100));
    let next = step(&c, &f, &heard(), at(29), &LIMITS);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    assert_eq!(step(&next.change, &f, &heard(), at(30), &LIMITS).decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_moved_head_ends_only_an_idle_resolution_and_decides_afresh() {
    const SPENT_RESOLUTIONS: u32 = 1;
    let mut c = change(State::Resolving { requested: true, base: BASE });
    c.resolutions = SPENT_RESOLUTIONS;
    c.owns_turn = true;
    let mut f = facts();
    f.delegate = Some(Delegate::Resolve { base: BASE });
    f.branch = Some(NEW);
    f.base_tip = MERGE;
    let live = Heard { delegate_live: true, ..heard() };
    for status in [Status::Unknown, Status::Pending] {
        let cancelled = decide(&c, &f, &Heard { delegate: status, ..live });
        assert_eq!(cancelled.change.state, State::WaitingProducer { base: BASE });
        assert_eq!(cancelled.decision, Decision::CancelMovedDelegate { head: NEW });
        assert_eq!(cancelled.change.since, at(1));
        assert_eq!(cancelled.change.last_head, Some(HEAD));
        assert_eq!(cancelled.change.resolutions, SPENT_RESOLUTIONS);
        assert!(!cancelled.change.owns_turn);
        assert_eq!(decide(&cancelled.change, &f, &live).decision, Decision::Wait { until: None });
        for mergeable in [Status::Passed, Status::Failed] {
            f.mergeable = mergeable;
            let ended = Heard { delegate: Status::Failed, ..heard() };
            let next = decide(&cancelled.change, &f, &ended);
            assert_resolution_reread(&next, mergeable, SPENT_RESOLUTIONS + 1);
            f.drift = Some(Cause::BranchMoved);
            let first = decide(&c, &f, &live);
            assert_eq!(first.decision, Decision::CancelMovedDelegate { head: NEW });
            let held = decide(&first.change, &f, &ended);
            assert_eq!(held.decision, Decision::Hold(Cause::BranchMoved));
            assert_eq!(
                held.change.state,
                State::Held {
                    was: Box::new(State::WaitingProducer { base: BASE }),
                    hold: crate::Hold::new(Cause::BranchMoved, at(1))
                }
            );
            let released = decide(&held.change, &f, &Heard { released: true, ..ended });
            assert_eq!(released.change.state, State::WaitingProducer { base: BASE });
            assert_eq!(released.change.resolutions, SPENT_RESOLUTIONS);
            f.drift = None;
            let next = decide(&released.change, &f, &ended);
            assert_resolution_reread(&next, mergeable, SPENT_RESOLUTIONS + 1);
        }
    }
    f.mergeable = Status::Failed;
    let waiting = Decision::Wait { until: Some(at(31)) };
    for (delegate, running, writer, head, status, expected) in [
        (f.delegate.clone(), true, false, Some(NEW), Status::Pending, waiting.clone()),
        (f.delegate.clone(), false, true, Some(NEW), Status::Pending, waiting.clone()),
        (f.delegate.clone(), false, false, Some(HEAD), Status::Pending, waiting.clone()),
        (f.delegate.clone(), false, false, None, Status::Pending, waiting.clone()),
        (f.delegate.clone(), false, false, Some(NEW), Status::Passed, Decision::None),
        (f.delegate.clone(), false, false, Some(NEW), Status::Failed, Decision::Hold(Cause::Failed)),
        (Some(Delegate::Merge { base: BASE, from: Some(HEAD) }), false, false, Some(NEW), Status::Pending, waiting),
    ] {
        f.delegate = delegate.clone();
        f.writer_taken = writer;
        f.branch = head;
        let next = decide(&c, &f, &Heard { delegate: status, delegate_running: running, ..live });
        assert_eq!(next.decision, expected, "{delegate:?}, {running}, {writer}, {head:?}, {status:?}");
        if status == Status::Passed {
            assert_eq!(next.change.state, State::Checking { head: NEW });
        }
    }
}

#[test]
fn a_moved_head_ends_only_an_idle_repair_and_decides_afresh() {
    for why in [
        Repair::Ci,
        Repair::Semantic,
        Repair::Landing { gate: 0 },
        Repair::LandingAt { gate: 0, candidate: MERGE, settled: None, below: None },
        Repair::Gate(1),
        Repair::Review { head: HEAD },
    ] {
        let mut c = change(State::Repairing { requested: true, why: why.clone() });
        c.repairs = 1;
        c.owns_turn = true;
        let mut f = facts();
        f.delegate = Some(Delegate::Repair(why.clone()));
        f.branch = Some(NEW);
        f.ci = Ci { head: NEW, status: Status::Failed };
        let live = Heard { delegate_live: true, ..heard() };
        for status in [Status::Unknown, Status::Pending] {
            let cancelled = decide(&c, &f, &Heard { delegate: status, ..live });
            assert_eq!(cancelled.decision, Decision::CancelMovedDelegate { head: NEW }, "{why:?}, {status:?}");
            assert_eq!(cancelled.change.state, State::WaitingProducer { base: BASE });
            assert_eq!(cancelled.change.last_head, Some(HEAD));
            assert_eq!(cancelled.change.repairs, 1);
            assert_eq!(cancelled.change.since, at(1));
            assert!(!cancelled.change.owns_turn);
            assert_eq!(decide(&cancelled.change, &f, &live).decision, Decision::Wait { until: None });
            let ended = Heard { delegate: Status::Failed, ..heard() };
            let next = decide(&cancelled.change, &f, &ended);
            assert_eq!(next.change.state, State::Checking { head: NEW });
            assert_eq!(next.change.last_head, Some(NEW));
            assert_eq!(next.decision, Decision::None);
        }
        for (running, writer, head) in
            [(true, false, Some(NEW)), (false, true, Some(NEW)), (false, false, Some(HEAD)), (false, false, None)]
        {
            f.writer_taken = writer;
            f.branch = head;
            let next = decide(&c, &f, &Heard { delegate_running: running, ..live });
            assert_eq!(next.decision, Decision::Wait { until: Some(at(31)) });
            assert_eq!(next.change.state, c.state);
        }
    }
}

#[test]
fn a_drift_hold_keeps_its_idle_repair_after_the_head_moves() {
    for why in [
        Repair::Ci,
        Repair::Semantic,
        Repair::Landing { gate: 0 },
        Repair::LandingAt { gate: 0, candidate: MERGE, settled: None, below: None },
        Repair::Gate(9),
        Repair::Review { head: HEAD },
    ] {
        let c = change(State::Held {
            was: Box::new(State::Repairing { requested: true, why: why.clone() }),
            hold: crate::Hold::new(Cause::BranchMoved, Wall::EPOCH),
        });
        let f = Facts {
            branch: Some(NEW),
            ci: Ci { head: NEW, status: Status::Failed },
            delegate: Some(Delegate::Repair(why)),
            drift: Some(Cause::BranchMoved),
            ..facts()
        };
        let next = decide(&c, &f, &Heard { delegate_live: true, ..heard() });
        assert_eq!(next.decision, Decision::None);
        assert_eq!(next.change, c);
    }
}

fn assert_resolution_reread(next: &crate::Stepped, mergeable: Status, resolutions: u32) {
    assert_eq!(next.change.last_head, Some(NEW));
    if mergeable == Status::Passed {
        assert_eq!(next.change.state, State::Checking { head: NEW });
        assert_eq!(next.decision, Decision::None);
    } else {
        assert_eq!(next.change.state, State::Resolving { requested: true, base: MERGE });
        assert_eq!(next.decision, Decision::Delegate(Delegate::Resolve { base: MERGE }));
        assert_eq!(next.change.resolutions, resolutions);
    }
}

#[test]
fn an_agent_with_an_open_question_never_stalls() {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    f.asking = true;
    for (state, early) in [
        (State::Producing { requested: true }, Early::None),
        (State::Producing { requested: true }, Early::Started(Box::new([StartedFrom { task: 11, head: HEAD }]))),
        (State::Producing { requested: true }, Early::Spent(Box::new([StartedFrom { task: 11, head: HEAD }]))),
        (State::Repairing { requested: true, why: Repair::Ci }, Early::None),
        (State::Resolving { requested: true, base: BASE }, Early::None),
    ] {
        let mut c = change(state);
        c.early = early;
        let next = step(&c, &f, &heard(), at(3600), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: None });
        assert_eq!(next.change.since, at(3600));
        assert_eq!(next.change.state, c.state);
    }
}

#[test]
fn a_live_delegate_waits_another_stall_without_polling_faster() {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    let h = Heard { delegate_live: true, ..heard() };
    for (state, early) in [
        (State::Producing { requested: true }, Early::None),
        (State::Producing { requested: true }, Early::Started(Box::new([StartedFrom { task: 11, head: HEAD }]))),
        (State::Producing { requested: true }, Early::Spent(Box::new([StartedFrom { task: 11, head: HEAD }]))),
        (State::Repairing { requested: true, why: Repair::Ci }, Early::None),
        (State::Resolving { requested: true, base: BASE }, Early::None),
    ] {
        let mut c = change(state);
        c.early = early;
        let next = step(&c, &f, &h, at(3600), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(3630)) });
        assert_eq!(next.change.since, at(3600));
        assert_eq!(next.change.state, c.state);
    }
}

#[test]
fn a_live_task_does_not_suspend_ci_or_gate_stalls() {
    let mut f = facts();
    f.ci.status = Status::Pending;
    let h = Heard { delegate_live: true, ..heard() };
    assert_eq!(
        step(&change(State::Checking { head: HEAD }), &f, &h, at(3600), &LIMITS).decision,
        Decision::Hold(Cause::Stalled)
    );
    f.ci.status = Status::Passed;
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([1]) });
    c.gates = Box::new([Gate {
        number: 1,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Clean,
        eager: false,
    }]);
    f.live_gate = Some(HEAD);
    assert_eq!(step(&c, &f, &h, at(3600), &LIMITS).decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_spent_record_bound_does_not_wrap_an_existing_hold() {
    let was = State::Checking { head: HEAD };
    let hold = crate::Hold {
        cause: Cause::BranchMoved,
        since: at(1),
        words: b"original branch evidence".as_slice().into(),
        judged: None,
    };
    let mut c = change(State::Held { was: Box::new(was), hold });
    c.gates = Box::new([Gate {
        number: 1,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Clean,
        eager: false,
    }]);
    let limits = Limits { gates: 0, ..LIMITS };
    let still = step(&c, &facts(), &heard(), at(2), &limits);
    assert_eq!(still.change.state, c.state);
    assert_eq!(still.decision, Decision::None);

    let lifted = released(&c, at(3));
    let next = step(&lifted, &facts(), &heard(), at(4), &limits);
    assert_eq!(next.decision, Decision::Hold(Cause::Failed));
}

#[test]
fn the_stall_counts_from_the_last_question() {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    f.asking = true;
    let c = change(State::Producing { requested: true });
    let asking = step(&c, &f, &heard(), at(3600), &LIMITS);
    f.asking = false;
    let waiting = step(&asking.change, &f, &heard(), at(3629), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(3630)) });
    assert_eq!(waiting.change.since, at(3600));
    let held = step(&waiting.change, &f, &heard(), at(3631), &LIMITS);
    assert_eq!(held.decision, Decision::Hold(Cause::Stalled));
    assert_eq!(
        held.change.state,
        State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Stalled, at(3631)) }
    );
}

#[test]
fn an_open_question_does_not_suspend_a_wait_on_ci() {
    let mut f = facts();
    f.asking = true;
    f.ci.status = Status::Pending;
    let next = step(&change(State::Checking { head: HEAD }), &f, &heard(), at(3600), &LIMITS);
    assert_eq!(next.decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_kept_queued_or_first_change_leaves_the_queue_without_losing_its_ready_time() {
    let mut f = facts();
    f.kept = true;
    f.first = true;
    for state in [State::Queued { head: HEAD, ready_since: at(0) }, State::First { head: HEAD, ready_since: at(0) }] {
        let mut c = change(state);
        c.ready_since = Some(at(0));
        c.owns_turn = true;
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
        assert_eq!(next.change.ready_since, Some(at(0)));
        assert!(!next.change.owns_turn);
        assert_eq!(next.decision, Decision::None);
    }
}

#[test]
fn a_kept_gating_change_waits_without_a_stall_deadline_or_a_ready_time() {
    let mut f = facts();
    f.kept = true;
    let c = change(State::Gating { head: HEAD, asked: Box::new([]) });
    let next = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(next.decision, Decision::Wait { until: None });
    assert_eq!(next.change.state, c.state);
    assert_eq!(next.change.ready_since, None);
}

#[test]
fn an_unkept_change_is_ready_again_at_its_old_time_with_its_gate_verdict() {
    let mut c = change(State::First { head: HEAD, ready_since: at(0) });
    c.ready_since = Some(at(0));
    c.owns_turn = true;
    c.gates = Box::new([Gate {
        number: 9,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    let mut f = facts();
    f.kept = true;
    f.gates = Box::new([GateReport { revision: 0, number: 9, head: HEAD, status: Status::Passed }]);
    let left = decide(&c, &f, &heard());
    let waiting = step(&left.change, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    f.kept = false;
    let ready = step(&waiting.change, &f, &heard(), at(61), &LIMITS);
    assert_eq!(ready.decision, Decision::Ready);
    assert_eq!(ready.change.state, State::Queued { head: HEAD, ready_since: at(0) });
    assert_eq!(ready.change.ready_since, Some(at(0)));
    assert!(!ready.change.owns_turn);
    // A verdict for another head cannot make the returning change ready.
    f.gates = Box::new([GateReport { revision: 0, number: 9, head: NEW, status: Status::Passed }]);
    let other = step(&waiting.change, &f, &heard(), at(62), &LIMITS);
    assert!(
        !matches!(other.decision, Decision::Ready | Decision::Effect(Effect::Merge { .. })),
        "a verdict for a different head cannot restore readiness: {:?}",
        other.decision
    );
    assert_ne!(other.change.state, ready.change.state);
}
#[test]
fn a_change_is_produced_opened_checked_queued_and_landed() {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    let one = decide(&change(State::Producing { requested: false }), &f, &heard());
    assert_eq!(one.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(one.change.state, State::Producing { requested: true });
    assert_eq!(decide(&one.change, &f, &heard()).decision, Decision::Wait { until: Some(at(31)) });
    f.branch = Some(HEAD);
    let two = decide(&one.change, &f, &heard());
    assert_eq!(two.change.state, State::Opening { requested: false });
    let three = decide(&two.change, &f, &heard());
    assert_eq!(three.decision, Decision::Effect(Effect::Open));
    assert_eq!(decide(&three.change, &f, &heard()).decision, Decision::Wait { until: Some(at(31)) });
    f.pull = Pull::Open { head: HEAD };
    let four = decide(&three.change, &f, &heard());
    assert_eq!(four.change.state, State::Checking { head: HEAD });
    let five = decide(&four.change, &f, &heard());
    assert_eq!(five.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    let six = decide(&five.change, &f, &heard());
    assert_eq!(six.decision, Decision::Ready);
    assert_eq!(six.change.state, State::Queued { head: HEAD, ready_since: at(1) });
    assert_eq!(decide(&six.change, &f, &heard()).decision, Decision::Wait { until: None });
    f.first = true;
    let seven = decide(&six.change, &f, &heard());
    assert_eq!(seven.change.state, State::First { head: HEAD, ready_since: at(1) });
    let eight = decide(&seven.change, &f, &heard());
    assert_eq!(eight.decision, Decision::Effect(Effect::Merge { head: HEAD, base: BASE }));
    assert_eq!(decide(&eight.change, &f, &heard()).decision, Decision::Wait { until: Some(at(31)) });
    f.pull = Pull::Merged { commit: MERGE };
    let nine = decide(&eight.change, &f, &heard());
    assert_eq!(nine.change.state, State::Landed { merge: MERGE, since: at(1) });
    assert_eq!(nine.decision, Decision::Finish { merge: MERGE });
}
fn failed_producer() -> (Change, Facts, Heard) {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    f.titled = false;
    let mut c = change(State::Producing { requested: false });
    c.last_head = None;
    let first = decide(&c, &f, &heard());
    assert_eq!(first.decision, Decision::Delegate(Delegate::Produce));
    let mut h = heard();
    h.delegate = Status::Failed;
    let failed = decide(&first.change, &f, &h);
    assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
    (failed.change, f, h)
}

#[test]
fn a_producer_that_pushed_then_failed_holds_without_taking_its_head() {
    let mut c = change(State::Producing { requested: true });
    c.last_head = None;
    let mut f = facts();
    f.pull = Pull::Missing;
    let failed = decide(&c, &f, &Heard { delegate: Status::Failed, ..heard() });
    assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
    assert_eq!(
        failed.change.state,
        State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Failed, at(1)) }
    );
    assert_eq!(failed.change.last_head, None);
}

#[test]
fn failed_repairs_and_resolutions_do_not_take_a_pushed_head() {
    for state in
        [State::Repairing { requested: true, why: Repair::Ci }, State::Resolving { requested: true, base: BASE }]
    {
        let c = change(state);
        let mut f = facts();
        f.branch = Some(NEW);
        let failed = decide(&c, &f, &Heard { delegate: Status::Failed, ..heard() });
        assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
        assert_eq!(
            failed.change.state,
            State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Failed, at(1)) }
        );
        assert_eq!(failed.change.last_head, Some(HEAD));
    }
}

#[test]
fn an_untitled_pushed_head_waits_for_a_successful_producer() {
    let mut f = facts();
    f.pull = Pull::Missing;
    f.titled = false;
    let mut c = change(State::Producing { requested: false });
    c.last_head = None;
    let fresh = decide(&c, &f, &heard());
    assert_eq!(fresh.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(fresh.change.last_head, None);
    for delegate in [Status::Pending, Status::Passed] {
        let waiting = decide(&fresh.change, &f, &Heard { delegate, ..heard() });
        assert_eq!(waiting.decision, Decision::Wait { until: Some(at(31)) });
        assert_eq!(waiting.change.state, State::Producing { requested: true });
        assert_eq!(waiting.change.last_head, None);
    }
    f.titled = true;
    let opening = decide(&fresh.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(opening.change.state, State::Opening { requested: false });
}

fn failed_ci_repair() -> (Change, Facts, Heard, Limits) {
    let limits = Limits { repairs: 3, questions: 4, ..LIMITS };
    let mut f = facts();
    f.ci.status = Status::Failed;
    let c = change(State::Checking { head: HEAD });
    let repair = step(&c, &f, &heard(), at(1), &limits);
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    let h = Heard { delegate: Status::Failed, ..heard() };
    let failed = step(&repair.change, &f, &h, at(2), &limits);
    assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
    assert_eq!(failed.change.repairs, 1, "a permanent failure does not exhaust three repairs");
    (failed.change, f, h, limits)
}

#[test]
fn a_released_failed_ci_repair_requests_one_replacement_despite_the_stale_failure() {
    // The change step is the lowest world: no connector or model causes this transition.
    let (mut c, f, h, limits) = failed_ci_repair();
    c.repairs = 3;
    let limits = Limits { repairs: 4, ..limits };
    let reset = step(&released(&c, at(3)), &f, &h, at(3), &limits);
    assert_eq!(reset.change.state, State::Repairing { requested: false, why: Repair::Ci });
    assert_eq!(reset.change.repairs, 3);
    let fresh = step(&reset.change, &f, &h, at(4), &limits);
    assert_eq!(fresh.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    assert_eq!(fresh.change.repairs, 4);
    assert_eq!(fresh.change.last_head, Some(HEAD));
    let pending = step(&fresh.change, &f, &heard(), at(5), &limits);
    assert_eq!(pending.decision, Decision::Wait { until: Some(at(34)) });
    assert_eq!(pending.change.repairs, 4);
}

fn failed_resolution(delegate: Delegate) -> (Change, Facts, Heard) {
    let mut c = change(State::Resolving { requested: true, base: BASE });
    c.resolutions = 1;
    let f = Facts { delegate: Some(delegate), ..facts() };
    let h = Heard { delegate: Status::Failed, ..heard() };
    let failed = step(&c, &f, &h, at(2), &LIMITS);
    assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
    assert_eq!(failed.change.last_head, Some(HEAD));
    (failed.change, f, h)
}

#[test]
fn a_released_failed_resolution_decides_from_fresh_facts_despite_the_stale_failure() {
    use crate::Way;
    for (terminal, delegate) in [
        ("resolution failed", Delegate::Resolve { base: BASE }),
        // The connector reports a cancelled delegate as Failed too.
        ("resolution cancelled", Delegate::Resolve { base: BASE }),
        ("merge job failed", Delegate::Merge { base: BASE, from: Some(HEAD) }),
    ] {
        let (c, f, h) = failed_resolution(delegate);
        for (mergeable, live, way, state, decision, resolutions, last_head) in [
            (Status::Passed, false, Way::Queue, State::Checking { head: NEW }, Decision::None, 0, Some(NEW)),
            (
                Status::Failed,
                false,
                Way::Queue,
                State::Resolving { requested: true, base: MERGE },
                Decision::Delegate(Delegate::Resolve { base: MERGE }),
                1,
                Some(NEW),
            ),
            (
                Status::Unknown,
                false,
                Way::Queue,
                State::WaitingProducer { base: BASE },
                Decision::Wait { until: Some(at(3630)) },
                0,
                Some(NEW),
            ),
            (
                Status::Pending,
                false,
                Way::Queue,
                State::WaitingProducer { base: BASE },
                Decision::Wait { until: Some(at(3630)) },
                0,
                Some(NEW),
            ),
            (
                Status::Failed,
                true,
                Way::Queue,
                State::WaitingProducer { base: BASE },
                Decision::Wait { until: None },
                0,
                Some(HEAD),
            ),
            (
                Status::Failed,
                false,
                Way::Turn,
                State::Preparing { from: NEW, main: BASE, ready_since: at(3600) },
                Decision::Effect(Effect::Prepare { head: NEW, main: BASE }),
                0,
                Some(NEW),
            ),
        ] {
            let mut held = c.clone();
            held.way = way;
            let fresh = Facts {
                branch: Some(NEW),
                pull: Pull::Open { head: NEW },
                base_tip: MERGE,
                merge_job: true,
                mergeable,
                settling: Some(at(4000)),
                ..f.clone()
            };
            let stale = Heard { delegate_live: live, ..h };
            let reset = step(&released(&held, at(3)), &fresh, &stale, at(3), &LIMITS);
            assert_eq!(reset.decision, Decision::None, "{terminal}");
            assert_eq!(reset.change.state, State::WaitingProducer { base: BASE }, "{terminal}");
            assert_eq!(reset.change.resolutions, 1, "{terminal}");
            // A live task is exempt; otherwise the moved head starts its wait here.
            let next = step(&reset.change, &fresh, &stale, at(3600), &LIMITS);
            assert_eq!(next.decision, decision, "{terminal}, {mergeable:?}, {way:?}, live={live}");
            assert_eq!(next.change.state, state, "{terminal}");
            assert_eq!(next.change.resolutions, 1 + resolutions, "{terminal}");
            assert_eq!(next.change.last_head, last_head, "{terminal}");
        }
        let fresh = Facts { branch: Some(NEW), base_tip: MERGE, mergeable: Status::Failed, merge_job: true, ..f };
        let reset = step(&released(&c, at(3)), &fresh, &h, at(3), &LIMITS);
        let replacement = step(&reset.change, &fresh, &h, at(4), &LIMITS);
        assert_eq!(replacement.decision, Decision::Delegate(Delegate::Resolve { base: MERGE }), "{terminal}");
        let pending = step(&replacement.change, &fresh, &heard(), at(5), &LIMITS);
        assert_eq!(pending.decision, Decision::Wait { until: Some(at(34)) }, "{terminal}");
        assert_eq!(pending.change.resolutions, 2, "{terminal}");
    }
}

#[test]
fn a_released_resolution_without_a_delegate_uses_the_fresh_head_and_base() {
    let (held, facts, _) = failed_resolution(Delegate::Resolve { base: BASE });
    for (mergeable, state, decision) in [
        (Status::Passed, State::Checking { head: NEW }, Decision::None),
        (
            Status::Failed,
            State::Resolving { requested: true, base: MERGE },
            Decision::Delegate(Delegate::Resolve { base: MERGE }),
        ),
    ] {
        let fresh =
            Facts { delegate: None, branch: Some(NEW), base_tip: MERGE, mergeable, merge_job: true, ..facts.clone() };
        let reset = step(&released(&held, at(3)), &fresh, &heard(), at(3), &LIMITS);
        let next = step(&reset.change, &fresh, &heard(), at(4), &LIMITS);
        assert_eq!(next.change.last_head, Some(NEW));
        assert_eq!(next.change.state, state);
        assert_eq!(next.decision, decision);
        let pending = step(&next.change, &fresh, &heard(), at(5), &LIMITS);
        assert!(!matches!(pending.decision, Decision::Delegate(Delegate::Resolve { .. } | Delegate::Merge { .. })));
    }
}

#[test]
fn a_released_failed_resolution_obeys_the_remaining_allowance_and_current_authority() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let cause = AuthorityHold {
        recovery: AuthorityRecovery { task: 7, spec: 0, hold: 2, tasks: 2 },
        lack: AuthorityLack::Tasks,
        had: 0,
        released: false,
    };
    let (c, mut f, h) = failed_resolution(Delegate::Resolve { base: BASE });
    f.branch = Some(NEW);
    f.base_tip = MERGE;
    f.mergeable = Status::Failed;
    f.merge_job = true;
    for (allowance, lacking, decision, count) in [
        (2, None, Decision::Delegate(Delegate::Resolve { base: MERGE }), 2),
        (1, None, Decision::Hold(Cause::Resolutions), 1),
        (2, Some(cause), Decision::Hold(Cause::Authority(cause)), 1),
    ] {
        let limits = Limits { resolutions: allowance, ..LIMITS };
        let stale = Heard { lacking, ..h };
        let reset = step(&released(&c, at(3)), &f, &stale, at(3), &limits);
        let next = step(&reset.change, &f, &stale, at(4), &limits);
        assert_eq!(next.decision, decision);
        assert_eq!(next.change.resolutions, count);
    }
}

#[test]
fn a_resolution_held_for_allowance_or_authority_keeps_its_release_path() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let authority = AuthorityHold {
        recovery: AuthorityRecovery { task: 7, spec: 0, hold: 2, tasks: 2 },
        lack: AuthorityLack::Tasks,
        had: 0,
        released: false,
    };
    let state = State::Resolving { requested: false, base: BASE };
    for why in [Cause::Resolutions, Cause::Authority(authority)] {
        let mut c = change(State::Held { was: Box::new(state.clone()), hold: crate::Hold::new(why, Wall::EPOCH) });
        c.resolutions = LIMITS.resolutions;
        let f = Facts { delegate: Some(Delegate::Resolve { base: BASE }), merge_job: true, ..facts() };
        let reset = step(&released(&c, at(3)), &f, &heard(), at(3), &LIMITS);
        assert_eq!(reset.change.state, state);
        let kept = if why == Cause::Resolutions { 0 } else { LIMITS.resolutions };
        assert_eq!(reset.change.resolutions, kept);
        let next = step(&reset.change, &f, &heard(), at(4), &LIMITS);
        assert_eq!(next.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
        assert_eq!(next.change.resolutions, kept, "the unrequested resolution was counted before the hold");
    }
}

#[test]
fn a_released_failed_ci_repairs_replacement_requires_current_authority() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let (c, f, h, limits) = failed_ci_repair();
    let reset = step(&released(&c, at(3)), &f, &h, at(3), &limits);
    let cause = AuthorityHold {
        recovery: AuthorityRecovery { task: c.task, spec: 0, hold: 2, tasks: 2 },
        lack: AuthorityLack::Tasks,
        had: 0,
        released: false,
    };
    let blocked = step(&reset.change, &f, &Heard { lacking: Some(cause), ..h }, at(4), &limits);
    assert_eq!(blocked.decision, Decision::Hold(Cause::Authority(cause)));
    assert_eq!(blocked.change.repairs, c.repairs);
    let bare = step(&released(&blocked.change, at(5)), &f, &Heard { lacking: Some(cause), ..h }, at(5), &limits);
    assert_eq!(bare.decision, Decision::Hold(Cause::Authority(AuthorityHold { released: true, ..cause })));
}

#[test]
fn a_released_failed_repair_keeps_its_reason_and_checks_the_current_base() {
    let (c, mut f, h, limits) = failed_ci_repair();
    for why in
        [Repair::Ci, Repair::Semantic, Repair::Gate(9), Repair::Landing { gate: 3 }, Repair::Review { head: NEW }]
    {
        let mut held = c.clone();
        held.state = State::Held {
            was: Box::new(State::Repairing { requested: true, why: why.clone() }),
            hold: crate::Hold::new(Cause::Failed, Wall::EPOCH),
        };
        let reset = step(&released(&held, at(3)), &f, &h, at(3), &limits);
        let fresh = step(&reset.change, &f, &h, at(4), &limits);
        assert_eq!(fresh.decision, Decision::Delegate(Delegate::Repair(why)));
        assert_eq!(fresh.change.repairs, 2);
        f.contains_base = Status::Failed;
        let updating = step(&reset.change, &f, &h, at(4), &limits);
        assert_eq!(updating.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
        assert_eq!(updating.change.repairs, 1, "taking the new base does not spend a repair");
        f.contains_base = Status::Passed;
    }
}

#[test]
fn a_released_change_makes_a_fresh_producer_after_its_first_failed_for_good() {
    let (c, mut f, h) = failed_producer();
    f.branch = Some(HEAD);
    let lifted = released(&c, at(1));
    let reset = decide(&lifted, &f, &h);
    assert_eq!(reset.change.state, State::Producing { requested: false });
    let fresh = decide(&reset.change, &f, &h);
    assert_eq!(fresh.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(fresh.change.state, State::Producing { requested: true });
    f.branch = None;
    assert_eq!(decide(&fresh.change, &f, &heard()).decision, Decision::Wait { until: Some(at(31)) });
    f.branch = Some(NEW);
    f.titled = true;
    let opened = decide(&fresh.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(opened.change.state, State::Opening { requested: false });
    assert_eq!(decide(&opened.change, &f, &heard()).decision, Decision::Effect(Effect::Open));
}

#[test]
fn a_released_failed_producers_replacement_needs_authority_and_a_bare_release_holds_again() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    for lack in [AuthorityLack::Tasks, AuthorityLack::Depth, AuthorityLack::Spend] {
        let (c, mut f, mut h) = failed_producer();
        f.branch = Some(HEAD);
        let cause = AuthorityHold {
            recovery: AuthorityRecovery { task: c.task, spec: 0, hold: 2, tasks: 2 },
            lack,
            had: 1,
            released: false,
        };
        if lack == AuthorityLack::Spend {
            h.spend = Some(crate::DelegateSpend {
                recovery: cause.recovery,
                left: cause.had,
                coding: cause.had + 1,
                review: 0,
            });
        } else {
            h.lacking = Some(cause);
        }
        let reset = decide(&released(&c, at(1)), &f, &h);
        let blocked = decide(&reset.change, &f, &h);
        assert_eq!(blocked.decision, Decision::Hold(Cause::Authority(cause)));
        let again = decide(&released(&blocked.change, at(1)), &f, &h);
        assert_eq!(again.decision, Decision::Hold(Cause::Authority(AuthorityHold { released: true, ..cause })));
        for released in [false, true] {
            let words = crate::authority_words(AuthorityHold { released, ..cause });
            assert!(words.ends_with(b"; or ask afresh; bare release holds again"));
            assert!(has_hold_words(&words, b"; cancel: task cancel 7 REASON"));
            assert_eq!(has_hold_words(&words, b"task release"), lack == AuthorityLack::Tasks);
            if lack == AuthorityLack::Tasks {
                assert!(has_hold_words(
                    &words,
                    b"task amend 7 --rev 0 --tasks 4 REASON; then release it: task release 7 --hold 2",
                ));
            }
        }
    }
}

fn has_hold_words(words: &[u8], expected: &[u8]) -> bool {
    for part in words.windows(expected.len()) {
        if part == expected {
            return true;
        }
    }
    false
}

#[test]
fn a_release_keeps_other_producing_holds_and_restarts_a_failed_producer_with_a_last_head() {
    let (mut c, f, h) = failed_producer();
    let stalled = change(State::Held {
        was: Box::new(State::Producing { requested: true }),
        hold: crate::Hold::new(Cause::Stalled, Wall::EPOCH),
    });
    let reset = decide(&released(&stalled, at(1)), &f, &h);
    assert_eq!(reset.change.state, State::Producing { requested: true });
    c.last_head = Some(HEAD);
    let reset = decide(&released(&c, at(1)), &f, &h);
    assert_eq!(reset.change.state, State::Producing { requested: false });
}

/// A conflict resolves under rules asking no update.
#[test]
fn a_conflict_under_rules_asking_no_update_is_resolved() {
    let c = change(State::First { head: HEAD, ready_since: at(0) });
    let mut f = facts();
    f.mergeable = Status::Failed;
    f.updates = false;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, State::Resolving { requested: true, base: BASE });
    assert_eq!(next.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
    assert_eq!(next.change.resolutions, 1);
}

#[test]
fn a_conflict_under_rules_asking_up_to_date_is_resolved() {
    let c = change(State::First { head: HEAD, ready_since: at(0) });
    let mut f = facts();
    f.mergeable = Status::Failed;
    f.updates = true;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, State::Resolving { requested: true, base: BASE });
    assert_eq!(next.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
    assert_eq!(next.change.resolutions, 1);
}

#[test]
fn a_head_already_behind_takes_its_base_before_its_ci() {
    for status in [Status::Unknown, Status::Pending] {
        for eager in [false, true] {
            let mut c = change(State::Checking { head: HEAD });
            c.gates = Box::new([Gate {
                number: 9,
                kind: GateKind::Agent,
                blocking: true,
                freshness: Freshness::Clean,
                eager,
            }]);
            let mut f = facts();
            f.contains_base = Status::Failed;
            f.ci.status = status;
            let next = decide(&c, &f, &heard());
            assert_eq!(next.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
            assert_eq!(next.change.state, State::Updating { from: HEAD, base: BASE, ready_since: at(1) });
            assert_eq!(next.change.updates, 1);
        }
    }
}

#[test]
fn a_green_head_already_behind_goes_to_its_gates() {
    let c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.contains_base = Status::Failed;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.change.updates, 0);
}

#[test]
fn a_red_head_already_behind_takes_its_base_before_repair() {
    let c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.contains_base = Status::Failed;
    f.ci.status = Status::Failed;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    assert_eq!(next.change.state, State::Updating { from: HEAD, base: BASE, ready_since: at(1) });
    assert_eq!((next.change.updates, next.change.repairs), (1, 0));
}

#[test]
fn an_unchecked_head_waits_until_its_base_containment_is_known() {
    let c = change(State::Checking { head: HEAD });
    for contains_base in [Status::Unknown, Status::Pending] {
        let mut f = facts();
        f.contains_base = contains_base;
        f.ci.status = Status::Pending;
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change.state, c.state);
        assert_eq!(next.change.updates, 0);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    }
}

#[test]
fn a_head_already_behind_waits_for_ci_read_at_that_head() {
    let c = change(State::Checking { head: HEAD });
    let mut f = facts();
    f.contains_base = Status::Failed;
    f.ci = Ci { head: NEW, status: Status::Pending };
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, c.state);
    assert_eq!(next.change.updates, 0);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
}

#[test]
fn a_clean_update_waits_for_its_ci_though_the_base_moves_again() {
    let mut c = change(State::Checking { head: HEAD });
    c.clean = Box::new([NEW]);
    c.updates = 1;
    let mut f = facts();
    f.contains_base = Status::Failed;
    f.ci.status = Status::Pending;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, c.state);
    assert_eq!(next.change.updates, 1);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
}

#[test]
fn an_unchecked_head_leaves_its_last_update_for_its_turn() {
    for updates in [LIMITS.updates - 1, LIMITS.updates, u32::MAX] {
        let mut c = change(State::Checking { head: HEAD });
        c.updates = updates;
        let mut f = facts();
        f.contains_base = Status::Failed;
        f.ci.status = Status::Pending;
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change.state, c.state);
        assert_eq!(next.change.updates, updates);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    }
}

#[test]
fn a_clean_update_preserves_the_turn_and_carries_a_review() {
    let gate = Gate { number: 9, kind: GateKind::Agent, blocking: true, freshness: Freshness::Clean, eager: false };
    let mut c = change(State::First { head: HEAD, ready_since: at(0) });
    c.gates = Box::new([gate]);
    c.ready_since = Some(at(0));
    c.owns_turn = true;
    let mut f = facts();
    f.contains_base = Status::Failed;
    f.gates = Box::new([GateReport { revision: 0, number: 9, head: HEAD, status: Status::Passed }]);
    let one = decide(&c, &f, &heard());
    assert_eq!(one.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    assert_eq!(one.change.state, State::Updating { from: HEAD, base: BASE, ready_since: at(0) });
    let mut h = heard();
    h.effect = EffectResult::Made;
    f.branch = Some(NEW);
    f.pull = Pull::Open { head: NEW };
    f.ci = Ci { head: NEW, status: Status::Pending };
    let two = decide(&one.change, &f, &h);
    assert_eq!(two.change.state, State::Checking { head: NEW });
    assert_eq!(two.change.clean.as_ref(), &[HEAD]);
    f.ci.status = Status::Passed;
    let three = decide(&two.change, &f, &heard());
    let four = decide(&three.change, &f, &heard());
    assert_eq!(four.change.state, State::First { head: NEW, ready_since: at(0) });
    assert_eq!(four.decision, Decision::Ready);
}
#[test]
fn a_conflict_leaves_the_queue_and_reasks_gates_after_resolution() {
    let mut c = change(State::Updating { from: HEAD, base: BASE, ready_since: at(0) });
    c.owns_turn = true;
    c.ready_since = Some(at(0));
    let mut h = heard();
    h.effect = EffectResult::Conflict;
    let one = decide(&c, &facts(), &h);
    assert_eq!(one.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
    assert_eq!(one.change.state, State::Resolving { requested: true, base: BASE });
    assert!(!one.change.owns_turn);
    h.effect = EffectResult::None;
    h.delegate = Status::Passed;
    let mut f = facts();
    f.branch = Some(NEW);
    let two = decide(&one.change, &f, &h);
    assert_eq!(two.change.state, State::Checking { head: NEW });
    assert!(two.change.clean.is_empty());
}
#[test]
fn an_update_conflict_resolves_after_release_and_keeps_its_resolution_bound() {
    let updating = State::Updating { from: HEAD, base: BASE, ready_since: at(0) };
    let held =
        change(State::Held { was: Box::new(updating.clone()), hold: crate::Hold::new(Cause::Failed, Wall::EPOCH) });
    let lifted = released(&held, at(2));
    let resumed = step(&lifted, &facts(), &heard(), at(3), &LIMITS);
    assert_eq!(resumed.change.state, updating);
    let mut h = heard();
    h.effect = EffectResult::Conflict;
    for mut c in [change(updating), resumed.change] {
        let one = decide(&c, &facts(), &h);
        assert_eq!(one.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
        assert_eq!(one.change.resolutions, 1);
        assert!(!one.change.owns_turn);
        c.resolutions = LIMITS.resolutions;
        assert_eq!(decide(&c, &facts(), &h).decision, Decision::Hold(Cause::Resolutions));
    }
}
fn released_failed_landing() -> Change {
    let mut held = change(State::Held {
        was: Box::new(State::Landing { head: HEAD }),
        hold: crate::Hold::new(Cause::Failed, at(0)),
    });
    held.ready_since = Some(at(0));
    crate::release(&held, crate::ReleaseTrigger::Task { owes_readback: true, close: false }, None, None, at(1))
        .expect("task release")
        .change
}

fn requeue_failed_landing(facts: &Facts) -> Change {
    let failure = Heard { effect: EffectResult::Failed, ..heard() };
    let resumed = decide(&released_failed_landing(), facts, &failure);
    assert_eq!(resumed.decision, Decision::None);
    assert!(!resumed.change.owns_turn);
    // The connector retires the failed effect after the release re-enters.
    let ready = decide(&resumed.change, facts, &heard());
    assert_eq!(ready.decision, Decision::Ready);
    assert_eq!(ready.change.state, State::Queued { head: HEAD, ready_since: at(0) });
    ready.change
}

#[test]
fn a_released_failed_merge_asks_afresh_after_reclaiming_the_turn() {
    let mut f = facts();
    let queued = requeue_failed_landing(&f);
    let waiting = decide(&queued, &f, &heard());
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change, queued, "another change can still own the turn");

    f.first = true;
    let first = decide(&queued, &f, &heard());
    assert_eq!(first.decision, Decision::None);
    assert!(first.change.owns_turn);
    let merge = decide(&first.change, &f, &heard());
    assert_eq!(merge.decision, Decision::Effect(Effect::Merge { head: HEAD, base: BASE }));
    assert_eq!(merge.change.state, State::Landing { head: HEAD });

    f.base_tip = MERGE;
    f.contains_head = Status::Passed;
    let made = Heard { effect: EffectResult::Made, ..heard() };
    let landed = decide(&merge.change, &f, &made);
    assert_eq!(landed.decision, Decision::Finish { merge: MERGE });
    assert_eq!(landed.change.state, State::Landed { merge: MERGE, since: at(1) });
}

fn retry_landing_with(f: &Facts) -> Decision {
    let first = decide(&requeue_failed_landing(f), f, &heard());
    decide(&first.change, f, &heard()).decision
}

#[test]
fn a_released_failed_merge_updates_to_the_moved_base() {
    let f = Facts {
        pull: Pull::Open { head: HEAD },
        expected_base: NEW,
        base_tip: NEW,
        base_read: NEW,
        base_ci: Ci { head: NEW, status: Status::Passed },
        contains_base: Status::Failed,
        first: true,
        ..facts()
    };
    assert_eq!(retry_landing_with(&f), Decision::Effect(Effect::Update { head: HEAD, base: NEW }));
}

#[test]
fn a_released_failed_merge_resolves_an_unmergeable_pull() {
    let f = Facts { mergeable: Status::Failed, first: true, ..facts() };
    assert_eq!(retry_landing_with(&f), Decision::Delegate(Delegate::Resolve { base: BASE }));
}

#[test]
fn a_persons_request_in_first_repairs_with_its_reviewed_head() {
    for (request, repairs, contains_base, expected, count) in [
        (Some(NEW), 0, Status::Passed, Decision::Delegate(Delegate::Repair(Repair::Review { head: NEW })), 1),
        (Some(NEW), LIMITS.repairs, Status::Passed, Decision::Hold(Cause::Repairs), LIMITS.repairs),
        (Some(NEW), 0, Status::Failed, Decision::Effect(Effect::Update { head: HEAD, base: BASE }), 0),
        (None, 0, Status::Passed, Decision::Effect(Effect::Merge { head: HEAD, base: BASE }), 0),
    ] {
        let mut c = change(State::First { head: HEAD, ready_since: at(0) });
        c.repairs = repairs;
        let mut f = facts();
        f.contains_base = contains_base;
        let h = Heard { review_request: request, ..heard() };
        let next = decide(&c, &f, &h);
        assert_eq!(next.decision, expected, "{request:?}, {repairs}, {contains_base:?}");
        assert_eq!(next.change.repairs, count);
    }
}

#[test]
fn a_failed_check_takes_the_base_before_a_repair_and_both_bounds_hold() {
    let mut f = facts();
    f.ci.status = Status::Failed;
    f.contains_base = Status::Failed;
    let one = decide(&change(State::Checking { head: HEAD }), &f, &heard());
    assert_eq!(one.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    f.contains_base = Status::Passed;
    let two = decide(&change(State::Checking { head: HEAD }), &f, &heard());
    assert_eq!(two.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    let mut capped = change(State::Checking { head: HEAD });
    capped.repairs = LIMITS.repairs;
    assert_eq!(decide(&capped, &f, &heard()).decision, Decision::Hold(Cause::Repairs));
    capped.state = State::Updating { from: HEAD, base: BASE, ready_since: at(0) };
    capped.resolutions = LIMITS.resolutions;
    let mut h = heard();
    h.effect = EffectResult::Conflict;
    assert_eq!(decide(&capped, &f, &h).decision, Decision::Hold(Cause::Resolutions));
}
#[test]
fn a_failed_clean_update_is_a_semantic_repair_and_a_broken_base_gets_one_queue_repair() {
    let mut c = change(State::Checking { head: HEAD });
    c.clean = Box::new([NEW]);
    let mut f = facts();
    f.ci.status = Status::Failed;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Delegate(Delegate::Repair(Repair::Semantic)));
    c.state = State::First { head: HEAD, ready_since: at(0) };
    f.ci.status = Status::Passed;
    f.base_ci.status = Status::Failed;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::QueueRepair);
    f.queue_repair_active = true;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Wait { until: None });
}

#[test]
fn a_semantic_repair_keeps_clean_predecessors_until_its_push_is_taken() {
    let mut c = change(State::Checking { head: HEAD });
    c.clean = Box::new([NEW]);
    let mut f = facts();
    f.ci.status = Status::Failed;
    let due = decide(&c, &f, &heard());
    assert_eq!(due.decision, Decision::Delegate(Delegate::Repair(Repair::Semantic)));
    assert_eq!(due.change.clean.as_ref(), &[NEW]);
    f.branch = Some(MERGE);
    let pushed = decide(&due.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(pushed.change.last_head, Some(MERGE));
    assert_eq!(pushed.change.state, State::Checking { head: MERGE });
    assert!(pushed.change.clean.is_empty());
}

#[test]
fn ci_and_gate_repairs_clear_clean_predecessors_when_due() {
    for why in [Repair::Ci, Repair::Gate(9), Repair::Review { head: NEW }] {
        let mut c = change(State::Repairing { requested: false, why: why.clone() });
        c.clean = Box::new([NEW]);
        let mut f = facts();
        f.ci.status = Status::Failed;
        let due = decide(&c, &f, &heard());
        assert_eq!(due.decision, Decision::Delegate(Delegate::Repair(why.clone())));
        assert!(due.change.clean.is_empty(), "{why:?}");
    }
}

#[test]
fn a_deleted_direct_branch_holds_then_recreates_and_gates_the_last_head() {
    let mut row = change(State::First { head: HEAD, ready_since: at(0) });
    row.owns_turn = true;
    let missing =
        Facts { direct: true, branch: None, pull: Pull::Missing, drift: Some(Cause::BranchMissing), ..facts() };
    let held = decide(&row, &missing, &heard());
    assert_eq!(held.decision, Decision::Hold(Cause::BranchMissing));
    let lifted = decide(&held.change, &missing, &Heard { released: true, ..heard() });
    assert_eq!(lifted.decision, Decision::Effect(Effect::CreateBranch { head: HEAD }));
    assert_eq!(lifted.change.state, State::Recreating { head: HEAD });
    let recreated = Facts { branch: Some(HEAD), drift: None, ..missing };
    let gated = decide(&lifted.change, &recreated, &Heard { effect: EffectResult::Made, ..heard() });
    assert_eq!(gated.decision, Decision::None);
    assert_eq!(gated.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
}

#[test]
fn release_reopens_a_closed_pull_and_recreates_a_deleted_branch() {
    let mut c = change(State::Held {
        was: Box::new(State::Checking { head: HEAD }),
        hold: crate::Hold::new(Cause::PullClosed, Wall::EPOCH),
    });
    let mut h = heard();
    h.released = true;
    let one = decide(&c, &facts(), &h);
    assert_eq!(one.decision, Decision::Effect(Effect::Reopen));
    assert_eq!(one.change.state, State::Reopening { requested: true, retarget: false });
    let mut f = facts();
    f.pull = Pull::Closed;
    assert_eq!(decide(&one.change, &f, &heard()).decision, Decision::Wait { until: Some(at(31)) });
    c.state = State::Held {
        was: Box::new(State::Checking { head: HEAD }),
        hold: crate::Hold::new(Cause::BranchMissing, Wall::EPOCH),
    };
    let two = decide(&c, &f, &h);
    assert_eq!(two.decision, Decision::Effect(Effect::CreateBranch { head: HEAD }));
    assert_eq!(two.change.state, State::Recreating { head: HEAD });
}
#[test]
fn a_released_opening_move_opens_before_checking_the_new_head() {
    for way in [crate::Way::Queue, crate::Way::Turn] {
        let mut c = change(State::Held {
            was: Box::new(State::Opening { requested: true }),
            hold: crate::Hold::new(Cause::BranchMoved, Wall::EPOCH),
        });
        c.way = way;
        let mut f = Facts { branch: Some(NEW), pull: Pull::Missing, ..facts() };
        let lifted = decide(&c, &f, &Heard { released: true, ..heard() });
        assert_eq!(lifted.change.last_head, Some(NEW));
        assert_eq!(lifted.change.state, State::Opening { requested: false });
        let opening = decide(&lifted.change, &f, &heard());
        assert_eq!(opening.decision, Decision::Effect(Effect::Open));
        assert_eq!(opening.change.state, State::Opening { requested: true });
        f.pull = Pull::Open { head: NEW };
        let opened = decide(&opening.change, &f, &heard());
        let expected = match way {
            crate::Way::Queue => State::Checking { head: NEW },
            crate::Way::Turn => State::Gating { head: NEW, asked: Box::new([]) },
        };
        assert_eq!(opened.change.state, expected);
        assert_eq!(opened.decision, Decision::None);
    }
}

#[test]
fn a_released_opening_move_finds_the_pull_already_open() {
    let c = change(State::Held {
        was: Box::new(State::Opening { requested: false }),
        hold: crate::Hold::new(Cause::BranchMoved, Wall::EPOCH),
    });
    let f = Facts { branch: Some(NEW), pull: Pull::Open { head: NEW }, ..facts() };
    let next = decide(&c, &f, &Heard { released: true, ..heard() });
    assert_eq!(next.change.last_head, Some(NEW));
    assert_eq!(next.change.state, State::Checking { head: NEW });
    assert_eq!(next.decision, Decision::None);
}

#[test]
fn a_requesters_branch_move_during_opening_still_opens_the_pull() {
    for requested in [false, true] {
        let c = change(State::Opening { requested });
        let f = Facts { pull: Pull::Missing, ..moved_branch(true) };
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change.last_head, Some(NEW));
        assert_eq!(next.change.state, State::Opening { requested: true });
        assert_eq!(next.decision, Decision::Effect(Effect::Open));
    }
}

#[test]
fn a_released_missing_requester_branch_without_a_head_has_no_producer() {
    let mut c = change(State::Held {
        was: Box::new(State::Opening { requested: false }),
        hold: crate::Hold::new(Cause::BranchMissing, Wall::EPOCH),
    });
    c.last_head = None;
    let mut f = Facts {
        requester_branch: true,
        branch: None,
        pull: Pull::Missing,
        drift: Some(Cause::BranchMissing),
        ..facts()
    };
    let lifted = decide(&c, &f, &Heard { released: true, ..heard() });
    assert_eq!(lifted.change.state, State::Opening { requested: false });
    let missing = decide(&lifted.change, &f, &heard());
    assert_eq!(missing.decision, Decision::Hold(Cause::BranchMissing));
    f.branch = Some(NEW);
    f.drift = None;
    let lifted = decide(&missing.change, &f, &Heard { released: true, ..heard() });
    let opening = decide(&lifted.change, &f, &heard());
    assert_eq!(opening.change.last_head, Some(NEW));
    assert_eq!(opening.decision, Decision::Effect(Effect::Open));
    assert_eq!(opening.change.state, State::Opening { requested: true });

    f.requester_branch = false;
    f.branch = None;
    f.drift = Some(Cause::BranchMissing);
    let produced = decide(&c, &f, &Heard { released: true, ..heard() });
    assert_eq!(produced.change.state, State::Producing { requested: false });
}

#[test]
fn a_release_never_checks_or_gates_without_an_open_pull() {
    let authority = crate::AuthorityHold {
        recovery: crate::AuthorityRecovery { task: 2, spec: 0, hold: 3, tasks: 7 },
        lack: crate::AuthorityLack::Tasks,
        had: 6,
        released: false,
    };
    for way in [crate::Way::Queue, crate::Way::Turn] {
        for (was, _) in movable_phases() {
            for why in [
                Cause::Failed,
                Cause::Repairs,
                Cause::Rejected,
                Cause::BranchMoved,
                Cause::Stalled,
                Cause::Resolutions,
                Cause::Updates,
                Cause::BranchMissing,
                Cause::PullClosed,
                Cause::Retargeted,
                Cause::Questions,
                Cause::Authority(authority),
            ] {
                for pull in [Pull::Missing, Pull::Closed] {
                    let mut c =
                        change(State::Held { was: Box::new(was.clone()), hold: crate::Hold::new(why, Wall::EPOCH) });
                    c.way = way;
                    let f = Facts { pull, ..facts() };
                    let next = decide(&c, &f, &Heard { released: true, ..heard() });
                    assert!(
                        !matches!(next.change.state, State::Checking { .. } | State::Gating { .. }),
                        "{way:?} {was:?} {why:?} {pull:?}: {:?}",
                        next.change.state
                    );
                }
            }
        }
    }
}

#[test]
fn a_reopened_pull_keeps_its_target_when_the_landing_tip_advances() {
    let c = change(State::Reopening { requested: true, retarget: false });
    let mut f = facts();
    f.base_tip = NEW;
    f.expected_base = NEW;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.change.state, State::Checking { head: HEAD });
    assert_eq!(next.decision, Decision::None);

    f.drift = Some(Cause::Retargeted);
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Hold(Cause::Retargeted));
}

#[test]
fn drift_writer_slots_and_stalls_do_not_write_over_a_branch() {
    let mut f = facts();
    f.writer_taken = true;
    assert_eq!(
        decide(&change(State::First { head: HEAD, ready_since: at(0) }), &f, &heard()).decision,
        Decision::Wait { until: Some(at(30)) }
    );
    f.writer_taken = false;
    f.drift = Some(Cause::BranchMoved);
    assert_eq!(
        decide(&change(State::First { head: HEAD, ready_since: at(0) }), &f, &heard()).decision,
        Decision::Hold(Cause::BranchMoved)
    );
    f.drift = None;
    let held = step(&change(State::Checking { head: HEAD }), &f, &heard(), at(31), &LIMITS);
    assert_eq!(held.change.state, State::Gating { head: HEAD, asked: Box::new([]) });
    f.ci.status = Status::Pending;
    assert_eq!(
        step(&change(State::Checking { head: HEAD }), &f, &heard(), at(31), &LIMITS).decision,
        Decision::Hold(Cause::Stalled)
    );
}
fn movable_phases() -> [(State, Option<Wall>); 7] {
    [
        (State::Opening { requested: false }, Some(at(30))),
        (State::Opening { requested: true }, Some(at(30))),
        (State::Checking { head: HEAD }, Some(at(30))),
        (State::Gating { head: HEAD, asked: Box::new([9]) }, Some(at(30))),
        (State::Queued { head: HEAD, ready_since: at(0) }, Some(at(30))),
        (State::First { head: HEAD, ready_since: at(0) }, Some(at(30))),
        (State::Ready { head: HEAD, ready_since: at(0) }, None),
    ]
}

fn moved_branch(requester_branch: bool) -> Facts {
    Facts { requester_branch, branch: Some(NEW), asking: false, ..facts() }
}

#[test]
fn a_move_of_a_requesters_held_branch_is_its_new_head_in_each_phase() {
    for (way, expected) in [
        (crate::Way::Queue, State::Checking { head: NEW }),
        (crate::Way::Turn, State::Gating { head: NEW, asked: Box::new([]) }),
    ] {
        for (state, _) in movable_phases() {
            let mut c = change(state);
            c.way = way;
            c.clean = Box::new([BASE]);
            c.gate_failures = Box::new([GateFailure { number: 9, count: 1 }]);
            c.owns_turn = true;
            c.repairs = LIMITS.repairs;
            c.resolutions = LIMITS.resolutions;
            c.updates = LIMITS.updates;
            let next = decide(&c, &moved_branch(true), &heard());
            assert_eq!(next.change.state, expected, "{:?}", c.state);
            assert_eq!(next.change.last_head, Some(NEW));
            assert_eq!(next.change.since, at(1));
            assert!(next.change.clean.is_empty());
            assert!(next.change.gate_failures.is_empty());
            assert!(!next.change.owns_turn);
            assert_eq!(next.change.repairs, c.repairs);
            assert_eq!(next.change.resolutions, c.resolutions);
            assert_eq!(next.change.updates, c.updates);
            assert_eq!(next.decision, Decision::None);
        }
    }
}

#[test]
fn a_move_of_its_own_branch_holds_only_when_unexplained() {
    for (state, _) in movable_phases() {
        let c = change(state);
        let mut f = moved_branch(false);
        let explained = decide(&c, &f, &heard());
        assert_eq!(explained.change.state, State::Checking { head: NEW });
        assert_eq!(explained.decision, Decision::None);
        f.drift = Some(Cause::BranchMoved);
        let unexplained = decide(&c, &f, &heard());
        assert_eq!(
            unexplained.change.state,
            State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::BranchMoved, at(1)) }
        );
        assert_eq!(unexplained.decision, Decision::Hold(Cause::BranchMoved));
    }
}

#[test]
fn a_requesters_branch_with_drift_or_a_writer_is_not_taken() {
    for (state, _) in movable_phases() {
        let c = change(state);
        for why in [Cause::BranchMoved, Cause::Retargeted, Cause::BranchMissing] {
            let mut f = moved_branch(true);
            f.drift = Some(why);
            let next = decide(&c, &f, &heard());
            assert_eq!(
                next.change.state,
                State::Held { was: Box::new(c.state.clone()), hold: crate::Hold::new(why, at(1)) }
            );
            assert_eq!(next.change.last_head, Some(HEAD));
            assert_eq!(next.decision, Decision::Hold(why));
        }
    }
    for (state, _) in movable_phases() {
        let c = change(state);
        let mut f = moved_branch(true);
        f.writer_taken = true;
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change, c);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    }
}

#[test]
fn a_held_change_on_its_requesters_branch_takes_the_head_at_release() {
    let mut c = change(State::Checking { head: HEAD });
    c.repairs = LIMITS.repairs;
    let mut f = facts();
    f.requester_branch = true;
    f.ci.status = Status::Failed;
    let held = decide(&c, &f, &heard()).change;
    f.branch = Some(NEW);
    let waiting = decide(&held, &f, &heard());
    assert_eq!(waiting.change, held);
    assert_eq!(waiting.decision, Decision::None);
    assert_eq!(
        waiting.change.state,
        State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Repairs, at(1)) }
    );

    let lifted = released(&waiting.change, at(1));
    let taken = decide(&lifted, &f, &heard());
    assert_eq!(taken.change.last_head, Some(NEW));
    assert_eq!(taken.change.state, State::Checking { head: NEW });
    assert_eq!(taken.change.repairs, 0);
    assert_eq!(taken.decision, Decision::None);
    f.pull = Pull::Open { head: NEW };
    for (head, status, advances) in
        [(HEAD, Status::Passed, false), (NEW, Status::Pending, false), (NEW, Status::Passed, true)]
    {
        f.ci = Ci { head, status };
        let next = decide(&taken.change, &f, &heard());
        if advances {
            assert!(matches!(next.change.state, State::Gating { head: NEW, .. }));
        } else {
            assert_eq!(next.change.state, State::Checking { head: NEW }, "CI {head:?}: {status:?}");
            assert_eq!(next.decision, Decision::Wait { until: Some(at(31)) }, "CI {head:?}: {status:?}");
        }
    }
}

#[test]
fn a_requesters_branch_move_during_landing_keeps_the_merge_head() {
    let c = change(State::Landing { head: HEAD });
    // The forge domain reports the change's outstanding merge entry as Pending.
    let merge_in_flight = Heard { effect: EffectResult::Pending, ..heard() };
    let next = decide(&c, &moved_branch(true), &merge_in_flight);
    assert_eq!(next.change, c);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
}

#[test]
fn an_explained_landing_head_move_without_a_pending_merge_is_rechecked() {
    let c = change(State::Landing { head: HEAD });
    let next = decide(&c, &moved_branch(true), &heard());
    assert_eq!(next.change.state, State::Checking { head: NEW });
    assert_eq!(next.change.last_head, Some(NEW));
    assert_eq!(next.decision, Decision::None);
}

#[test]
fn generated_phase_cells_decide_the_same_from_the_same_snapshot() {
    let states = [
        State::Producing { requested: false },
        State::Producing { requested: true },
        State::Opening { requested: false },
        State::Opening { requested: true },
        State::Recreating { head: HEAD },
        State::Reopening { requested: true, retarget: false },
        State::Checking { head: HEAD },
        State::Gating { head: HEAD, asked: Box::new([]) },
        State::CancellingGates { head: HEAD },
        State::Queued { head: HEAD, ready_since: at(0) },
        State::First { head: HEAD, ready_since: at(0) },
        State::Updating { from: HEAD, base: BASE, ready_since: at(0) },
        State::Resolving { requested: true, base: BASE },
        State::Repairing { requested: true, why: Repair::Ci },
        State::Landing { head: HEAD },
        State::Landed { merge: MERGE, since: at(1) },
        State::Held {
            was: Box::new(State::Checking { head: HEAD }),
            hold: crate::Hold::new(Cause::Stalled, Wall::EPOCH),
        },
    ];
    let statuses = [Status::Unknown, Status::Pending, Status::Passed, Status::Failed];
    let effects =
        [EffectResult::None, EffectResult::Pending, EffectResult::Made, EffectResult::Conflict, EffectResult::Failed];
    for state in states {
        for status in statuses {
            for effect in effects {
                let mut f = facts();
                f.ci.status = status;
                f.mergeable = status;
                let mut h = heard();
                h.delegate = status;
                h.effect = effect;
                let c = change(state.clone());
                assert_eq!(decide(&c, &f, &h), decide(&c, &f, &h));
            }
        }
    }
}
#[test]
fn queue_age_precedes_later_priority_and_priority_breaks_young_ties() {
    let ready = [
        Ready { task: 1, priority: 20, since: at(1) },
        Ready { task: 2, priority: 10, since: at(15) },
        Ready { task: 3, priority: 1, since: at(17) },
    ];
    assert_eq!(first(&ready, Duration::from_secs(10), at(20)), Some(1));
    assert_eq!(first(&ready, Duration::from_secs(10), at(18)), Some(1));
    assert_eq!(first(&ready[1..], Duration::from_secs(10), at(18)), Some(3));
}
#[test]
fn generated_queue_order_agrees_with_an_independent_rank_statement() {
    for seed in 0..200_u64 {
        let now = at(100);
        let window = Duration::from_secs(20);
        let mut ready = [Ready { task: 0, priority: 0, since: at(0) }; 4];
        for (index, item) in ready.iter_mut().enumerate() {
            let number = u64::try_from(index).expect("index fits");
            *item = Ready {
                task: number + 1,
                priority: i32::try_from((seed.wrapping_mul(17).wrapping_add(number * 13)) % 9).expect("rank fits"),
                since: at(60 + ((seed.wrapping_mul(31).wrapping_add(number * 11)) % 39)),
            };
        }
        let mut expected = ready[0];
        for item in &ready[1..] {
            let item_aged = now.as_nanos() - item.since.as_nanos() >= window.as_nanos();
            let old_aged = now.as_nanos() - expected.since.as_nanos() >= window.as_nanos();
            let item_wins = if item_aged != old_aged {
                item_aged
            } else if item_aged && item.since != expected.since {
                item.since < expected.since
            } else if item.priority != expected.priority {
                item.priority < expected.priority
            } else if item.since != expected.since {
                item.since < expected.since
            } else {
                item.task < expected.task
            };
            if item_wins {
                expected = *item;
            }
        }
        assert_eq!(first(&ready, window, now), Some(expected.task), "seed {seed}");
    }
}

#[test]
fn a_settle_window_does_not_extend_the_changes_stall() {
    let mut f = facts();
    f.mergeable = Status::Pending;
    f.settling = Some(at(50));
    let decision =
        step(&change(State::First { head: HEAD, ready_since: at(0) }), &f, &heard(), at(40), &LIMITS).decision;
    assert_eq!(decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_pending_wait_past_the_settle_window_stalls_as_any_wait() {
    let mut f = facts();
    f.mergeable = Status::Pending;
    f.settling = Some(at(40));
    let decision =
        step(&change(State::First { head: HEAD, ready_since: at(0) }), &f, &heard(), at(40), &LIMITS).decision;
    assert_eq!(decision, Decision::Hold(Cause::Stalled));
}

fn reviewing() -> Change {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    c.gates = Box::new([Gate {
        number: 9,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    c
}

#[test]
fn a_failed_review_is_asked_again_at_the_same_head() {
    let failed = crate::review_failed(&reviewing(), 9, HEAD, at(2), &LIMITS);
    assert_eq!(failed.gate_failures.as_ref(), &[GateFailure { number: 9, count: 1 }]);
    let next = step(&failed, &facts(), &heard(), at(3), &LIMITS);
    assert_eq!(next.decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
    assert_eq!(next.change.repairs, 0);
    assert_eq!(next.change.state, State::Gating { head: HEAD, asked: Box::new([9]) });
    assert!(
        decide(&next.change, &facts(), &heard()).decision == Decision::Wait { until: Some(at(33)) },
        "a repeated snapshot does not request another review"
    );
}

#[test]
fn a_third_failed_review_holds_the_change() {
    let failed = crate::review_failed(&reviewing(), 9, HEAD, at(2), &LIMITS);
    let retry = step(&failed, &facts(), &heard(), at(3), &LIMITS);
    let twice = crate::review_failed(&retry.change, 9, HEAD, at(4), &LIMITS);
    let retry = step(&twice, &facts(), &heard(), at(5), &LIMITS);
    assert_eq!(retry.decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
    let three = crate::review_failed(&retry.change, 9, HEAD, at(6), &LIMITS);
    let next = step(&three, &facts(), &heard(), at(7), &LIMITS);
    assert_eq!(next.decision, Decision::Hold(Cause::Failed));
    assert_eq!(next.change.repairs, 0);
    assert_eq!(next.change.gate_failures.as_ref(), &[GateFailure { number: 9, count: 3 }]);
    assert_eq!(decide(&next.change, &facts(), &heard()).decision, Decision::None);
}

#[test]
fn a_new_head_starts_its_review_failures_at_zero() {
    let mut c = reviewing();
    c.gate_failures = Box::new([GateFailure { number: 9, count: 2 }]);
    c.state = State::Checking { head: NEW };
    let mut f = facts();
    f.branch = Some(NEW);
    f.pull = Pull::Open { head: NEW };
    f.ci.head = NEW;
    let checked = decide(&c, &f, &heard());
    assert!(checked.change.gate_failures.is_empty());
    let review = decide(&checked.change, &f, &heard());
    let failed = crate::review_failed(&review.change, 9, NEW, at(2), &LIMITS);
    assert_eq!(failed.gate_failures.as_ref(), &[GateFailure { number: 9, count: 1 }]);
    assert_eq!(decide(&failed, &f, &heard()).decision, Decision::Delegate(Delegate::Gate { number: 9, head: NEW }));
}

#[test]
fn each_gate_has_its_own_failure_count() {
    let mut c = reviewing();
    c.gates = Box::new([c.gates[0], Gate { number: 10, ..c.gates[0] }]);
    c.state = State::Gating { head: HEAD, asked: Box::new([9, 10]) };
    let one = crate::review_failed(&c, 9, HEAD, at(2), &LIMITS);
    let two = crate::review_failed(&one, 10, HEAD, at(3), &LIMITS);
    assert_eq!(
        two.gate_failures.as_ref(),
        &[GateFailure { number: 9, count: 1 }, GateFailure { number: 10, count: 1 }]
    );
    assert_eq!(decide(&two, &facts(), &heard()).decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
}

#[test]
fn a_release_resets_failed_review_tries_before_any_forge_read() {
    let mut c = change(State::Held {
        was: Box::new(State::Gating { head: HEAD, asked: Box::new([]) }),
        hold: crate::Hold::new(Cause::Failed, Wall::EPOCH),
    });
    c.gate_failures = Box::new([GateFailure { number: 1, count: 3 }]);
    c.repairs = LIMITS.repairs;
    let lifted = released(&c, at(5));
    assert_eq!(lifted.state, State::Gating { head: HEAD, asked: Box::new([]) });
    assert!(lifted.gate_failures.is_empty());
    assert_eq!(lifted.released, Some(Cause::Failed));
    assert_eq!(lifted.repairs, LIMITS.repairs);
    assert_eq!(lifted.since, at(5));
    let decided = step(&lifted, &facts(), &heard(), at(10), &LIMITS);
    assert_eq!(decided.change.released, None);
    assert_eq!(decided.change.since, at(5), "a slow read does not restart the release's stall clock");
}

#[test]
fn a_cancel_ends_every_held_cause_unless_the_change_landed() {
    for why in [Cause::Repairs, Cause::Resolutions, Cause::Rejected, Cause::Stalled] {
        let c = change(State::Held {
            was: Box::new(State::Gating { head: HEAD, asked: Box::new([]) }),
            hold: crate::Hold::new(why, Wall::EPOCH),
        });
        let mut h = heard();
        h.cancelled = true;
        let ended = decide(&c, &facts(), &h);
        assert_eq!(ended.decision, Decision::Cancel, "{why:?}");
        assert_eq!(ended.change.state, State::Ended, "{why:?}");
        assert_eq!(ended.change.ended_held, Some(why), "{why:?}");
        let mut f = facts();
        f.pull = Pull::Merged { commit: MERGE };
        let landed = decide(&c, &f, &h);
        assert_eq!(landed.change.state, State::Landed { merge: MERGE, since: at(1) });
        assert_eq!(landed.decision, Decision::Finish { merge: MERGE });
        assert_eq!(landed.change.ended_held, None);
    }
}

#[test]
fn a_cancel_without_a_hold_keeps_no_ending_hold() {
    let c = change(State::Queued { head: HEAD, ready_since: at(0) });
    let mut h = heard();
    h.cancelled = true;
    let ended = decide(&c, &facts(), &h);
    assert_eq!(ended.change.state, State::Ended);
    assert_eq!(ended.change.ended_held, None);
}

#[test]
fn an_ended_change_takes_no_hold_past_a_bound() {
    for ended_held in [None, Some(Cause::Repairs)] {
        let mut c = change(State::Ended);
        c.ended_held = ended_held;
        c.clean = Box::new([HEAD]);
        let limits = Limits { clean_heads: 0, ..LIMITS };
        let ended = step(&c, &facts(), &heard(), at(1), &limits);
        assert_eq!(ended.change.state, State::Ended);
        assert_eq!(ended.change.ended_held, ended_held);
        assert_eq!(ended.decision, Decision::Cancel);
    }
}

#[test]
fn every_delegate_checks_authority_before_becoming_pending() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let cause = AuthorityHold {
        recovery: AuthorityRecovery { task: 2, spec: 0, hold: 3, tasks: 7 },
        lack: AuthorityLack::Tasks,
        had: 6,
        released: false,
    };
    let mut standing = heard();
    standing.lacking = Some(cause);
    let mut f = facts();
    f.ci.status = Status::Failed;
    for state in [
        State::Producing { requested: false },
        State::Repairing { requested: false, why: Repair::Ci },
        State::Resolving { requested: false, base: BASE },
    ] {
        let c = change(state);
        if let State::Producing { .. } = c.state {
            f.branch = None;
        } else {
            f.branch = Some(HEAD);
        }
        let next = decide(&c, &f, &standing);
        assert_eq!(next.decision, Decision::Hold(Cause::Authority(cause)));
        assert_eq!(
            next.change.state,
            State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Authority(cause), at(1)) }
        );
        assert_eq!((next.change.repairs, next.change.resolutions), (0, 0));
    }
}

#[test]
fn a_change_step_ignores_only_spend_shortages_when_budgets_are_off() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery, DelegateSpend};
    use jig_domain_contract::settings::Budgets;
    let c = change(State::Producing { requested: false });
    let mut f = facts();
    f.branch = None;
    let recovery = AuthorityRecovery { task: c.task, spec: 0, hold: 1, tasks: 2 };
    let short = AuthorityHold { recovery, lack: AuthorityLack::Spend, had: 2, released: false };
    let mut h = heard();
    h.spend = Some(DelegateSpend { recovery, left: short.had, coding: short.had + 1, review: 0 });
    assert_eq!(decide(&c, &f, &h).decision, Decision::Hold(Cause::Authority(short)));

    f.budgets = Budgets::Off;
    assert_eq!(decide(&c, &f, &h).decision, Decision::Delegate(Delegate::Produce));
    h.lacking = Some(short);
    assert_eq!(decide(&c, &f, &h).decision, Decision::Delegate(Delegate::Produce));
    for (lack, had) in [(AuthorityLack::Tasks, 1), (AuthorityLack::Depth, 0)] {
        let cause = AuthorityHold { lack, had, ..short };
        h.lacking = Some(cause);
        assert_eq!(decide(&c, &f, &h).decision, Decision::Hold(Cause::Authority(cause)));
    }
}

#[test]
fn a_bare_authority_release_holds_again_and_a_funded_one_retries() {
    use crate::{AuthorityHold, AuthorityLack, AuthorityRecovery};
    let mut f = facts();
    f.branch = None;
    for lack in [AuthorityLack::Tasks, AuthorityLack::Depth, AuthorityLack::Spend] {
        let cause = AuthorityHold {
            recovery: AuthorityRecovery { task: u64::MAX, spec: u64::MAX, hold: u64::MAX, tasks: u64::MAX },
            lack,
            had: 6,
            released: false,
        };
        let c = change(State::Held {
            was: Box::new(State::Producing { requested: false }),
            hold: crate::Hold::new(Cause::Authority(cause), Wall::EPOCH),
        });
        let lifted = released(&c, at(1));
        let mut h = heard();
        h.lacking = Some(cause);
        let bare = decide(&lifted, &f, &h);
        assert_eq!(bare.decision, Decision::Hold(Cause::Authority(AuthorityHold { released: true, ..cause })));
        h.lacking = None;
        let funded = decide(&lifted, &f, &h);
        let retry = decide(&funded.change, &f, &h);
        assert_eq!(retry.decision, Decision::Delegate(Delegate::Produce));
    }
}
mod follow;
mod moves;
mod turn;
mod update_turn;

#[test]
fn ci_failing_while_a_review_runs_cancels_it_then_repairs() {
    let c = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    let mut f = facts();
    f.ci.status = Status::Failed;
    f.live_gate = Some(HEAD);
    let cancelled = decide(&c, &f, &heard());
    assert_eq!(cancelled.decision, Decision::CancelGates { head: HEAD });
    assert_eq!(cancelled.change.state, State::CancellingGates { head: HEAD });
    assert_eq!(cancelled.change.repairs, 0);
    let waiting = decide(&cancelled.change, &f, &heard());
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(30)) });
    assert_eq!(waiting.change.repairs, 0);
    f.live_gate = None;
    let repair = decide(&waiting.change, &f, &heard());
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    assert_eq!(repair.change.repairs, 1);
    let again = decide(&repair.change, &f, &heard());
    assert_eq!(again.decision, Decision::Wait { until: Some(at(31)) });
    assert_eq!(again.change.repairs, 1);
}

#[test]
fn ci_failing_with_no_live_gate_repairs_at_once() {
    let c = change(State::Gating { head: HEAD, asked: Box::new([]) });
    let mut f = facts();
    f.ci.status = Status::Failed;
    let repair = decide(&c, &f, &heard());
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    assert_eq!(repair.change.repairs, 1);
}

#[test]
fn a_live_gate_keeps_its_delegate_slot_until_it_ends() {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    let gate = Gate { number: 9, kind: GateKind::Agent, blocking: true, freshness: Freshness::Exact, eager: false };
    c.gates = Box::new([gate, Gate { number: 10, ..gate }]);
    let mut f = facts();
    f.live_gate = Some(HEAD);
    let waiting = decide(&c, &f, &heard());
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(30)) });
    assert_eq!(waiting.change.state, c.state);
    f.live_gate = None;
    f.gates = Box::new([GateReport { revision: 0, number: 9, head: HEAD, status: Status::Passed }]);
    let second = decide(&waiting.change, &f, &heard());
    assert_eq!(second.decision, Decision::Delegate(Delegate::Gate { number: 10, head: HEAD }));
}

#[test]
fn cancelled_gates_preserve_the_semantic_repair_and_its_bound() {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    c.clean = Box::new([BASE]);
    let mut f = facts();
    f.ci.status = Status::Failed;
    f.live_gate = Some(HEAD);
    let cancelled = decide(&c, &f, &heard());
    f.live_gate = None;
    let repair = decide(&cancelled.change, &f, &heard());
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Semantic)));
    c.repairs = LIMITS.repairs;
    let cancelled = decide(&c, &Facts { live_gate: Some(HEAD), asking: false, ..f.clone() }, &heard());
    let held = decide(&cancelled.change, &f, &heard());
    assert_eq!(held.decision, Decision::Hold(Cause::Repairs));
    assert_eq!(held.change.repairs, LIMITS.repairs);
}

#[test]
fn a_live_advisory_gate_does_not_hold_a_green_head() {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([9]) });
    c.gates = Box::new([Gate {
        number: 9,
        kind: GateKind::Agent,
        blocking: false,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    let mut f = facts();
    f.live_gate = Some(HEAD);
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Ready);
    f.ci.status = Status::Failed;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::CancelGates { head: HEAD });
}

mod empty_repair;
mod green;
mod merge;
mod passing;
mod producer;
mod relay;
mod release;
mod verifying;

#[test]
fn a_changes_questions_default_to_none() {
    let questions = Questions::default();
    assert_eq!(questions.route, Route::None);
    assert_eq!(questions.taken, 0);
    assert!(questions.open.is_empty());
}

#[test]
fn the_open_bound_leaves_room_for_the_one_past_the_bound() {
    // The reference's bound.
    const QUESTIONS: usize = 4;
    const { assert!(QUESTIONS_OPEN > QUESTIONS) };
}

fn pending_facts(pending: Box<[Pending]>) -> Facts {
    Facts { pending, branch: None, pull: Pull::Missing, kept: true, ..facts() }
}

#[test]
fn a_follow_change_waits_for_every_dependency_without_starting_from_it() {
    let c = change(State::Producing { requested: false });
    for kind in [PendingKind::Change { checked: Some(HEAD), kept: false }, PendingKind::Elsewhere] {
        let mut f = pending_facts(Box::new([Pending { task: 11, kind }]));
        f.follows = true;
        let waiting = step(&c, &f, &heard(), at(60), &LIMITS);
        assert_eq!(waiting.decision, Decision::Wait { until: None });
        assert_eq!(waiting.change.state, State::Producing { requested: false });
        assert_eq!(waiting.change.early, Early::None);
        f.pending = Box::new([]);
        let started = step(&waiting.change, &f, &heard(), at(90), &LIMITS);
        assert_eq!(started.decision, Decision::Delegate(Delegate::Produce));
        assert_eq!(started.change.early, Early::None);
        assert_eq!(started.change.since, at(90));
    }
}

#[test]
fn a_change_with_a_pending_change_without_a_checked_head_waits_with_no_stall() {
    let c = change(State::Producing { requested: false });
    let mut f =
        pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Change { checked: None, kept: false } }]));
    let waiting = decide(&c, &f, &heard());
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.state, State::Producing { requested: false });
    assert_eq!(waiting.change.early, Early::None);
    let waiting = step(&waiting.change, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.state, State::Producing { requested: false });
    f.pending = Box::new([Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } }]);
    let started = step(&waiting.change, &f, &heard(), at(61), &LIMITS);
    assert_eq!(started.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(started.change.early, Early::Started(Box::new([StartedFrom { task: 11, head: HEAD }])));
    assert_eq!(started.change.since, at(61));
    assert_eq!(step(&started.change, &f, &heard(), at(62), &LIMITS).decision, Decision::Wait { until: None });
}

fn dependency_wait(c: &Change, mut f: Facts, h: &Heard) {
    let waiting = step(c, &f, h, at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.since, at(60));
    assert_eq!(waiting.change.state, c.state);
    f.pending = Box::new([]);
    assert_eq!(step(c, &f, h, at(60), &LIMITS).decision, Decision::Hold(Cause::Stalled));
}

#[test]
fn a_passed_producer_without_a_head_waits_for_dependencies_without_a_stall() {
    let c = change(State::Producing { requested: true });
    let f = pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Other }]));
    dependency_wait(&c, f, &Heard { delegate: Status::Passed, ..heard() });
}

#[test]
fn a_writer_taken_at_producing_waits_for_dependencies_without_a_stall() {
    let c = change(State::Producing { requested: true });
    let mut f = pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Other }]));
    f.writer_taken = true;
    dependency_wait(&c, f, &heard());
}

#[test]
fn a_catch_ups_unknown_containment_waits_for_dependencies_without_a_stall() {
    let c = change(State::Producing { requested: false });
    let mut f = pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Other }]));
    f.catch_up = Some(BASE);
    f.contains_catch_up = Status::Unknown;
    dependency_wait(&c, f, &heard());
}

#[test]
fn dependencies_finishing_before_an_early_start_leave_a_fresh_producer_stall() {
    let c = change(State::Producing { requested: false });
    let mut f = pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Other }]));
    let waiting = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    f.pending = Box::new([]);
    let started = step(&waiting.change, &f, &heard(), at(90), &LIMITS);
    assert_eq!(started.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(started.change.early, Early::None);
    assert_eq!(started.change.since, at(90));
    assert_eq!(step(&started.change, &f, &heard(), at(91), &LIMITS).decision, Decision::Wait { until: Some(at(120)) });
}

#[test]
fn a_change_whose_pending_changes_have_heads_starts_early_from_them() {
    let c = change(State::Producing { requested: false });
    let f = pending_facts(Box::new([
        Pending { task: 19, kind: PendingKind::Change { checked: Some(NEW), kept: false } },
        Pending { task: 12, kind: PendingKind::Elsewhere },
        Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } },
    ]));
    let started = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(started.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(started.change.state, State::Producing { requested: true });
    assert_eq!(
        started.change.early,
        Early::Started(Box::new([StartedFrom { task: 19, head: NEW }, StartedFrom { task: 11, head: HEAD },]))
    );
    assert_eq!(started.change.since, at(60));
    let repeated = step(&started.change, &f, &heard(), at(61), &LIMITS);
    assert_eq!(repeated.decision, Decision::Wait { until: None });
    let mut pushed = f;
    pushed.branch = Some(NEW);
    let opening = step(&repeated.change, &pushed, &heard(), at(62), &LIMITS);
    assert_eq!(opening.change.state, State::Opening { requested: false });
    assert_eq!(opening.change.early, started.change.early);
}

#[test]
fn a_pending_dependency_kept_by_its_own_dependency_blocks_the_early_start() {
    let c = change(State::Producing { requested: false });
    let f = pending_facts(Box::new([
        Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } },
        Pending { task: 12, kind: PendingKind::Change { checked: Some(NEW), kept: true } },
    ]));
    let waiting = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.state, State::Producing { requested: false });
    assert_eq!(waiting.change.early, Early::None);
}

#[test]
fn a_pending_other_dependency_blocks_the_early_start() {
    let c = change(State::Producing { requested: false });
    let f = pending_facts(Box::new([
        Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } },
        Pending { task: 12, kind: PendingKind::Other },
    ]));
    let waiting = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.state, State::Producing { requested: false });
    assert_eq!(waiting.change.early, Early::None);
}

#[test]
fn only_elsewhere_dependencies_start_the_producer_with_no_heads() {
    let c = change(State::Producing { requested: false });
    let f = pending_facts(Box::new([Pending { task: 12, kind: PendingKind::Elsewhere }]));
    let started = decide(&c, &f, &heard());
    assert_eq!(started.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(started.change.state, State::Producing { requested: true });
    assert_eq!(started.change.early, Early::Started(Box::new([])));
}

#[test]
fn a_conflicting_early_start_cancels_its_producer_and_waits() {
    let c = change(State::Producing { requested: false });
    let mut f =
        pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } }]));
    let started = decide(&c, &f, &heard());
    let mut h = Heard { start_conflict: Some(HEAD), ..heard() };
    f.writer_taken = true;
    let cancelled = decide(&started.change, &f, &h);
    assert_eq!(cancelled.decision, Decision::CancelProducer);
    assert_eq!(cancelled.change.early, Early::Spent(Box::new([StartedFrom { task: 11, head: HEAD }])));
    assert_eq!(cancelled.change.state, State::Producing { requested: false });
    let waiting = step(&cancelled.change, &f, &h, at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    f.pending = Box::new([]);
    assert_eq!(step(&waiting.change, &f, &h, at(61), &LIMITS).decision, Decision::Wait { until: None });
    f.pending = Box::new([Pending { task: 11, kind: PendingKind::Change { checked: Some(NEW), kept: false } }]);
    f.writer_taken = false;
    h.start_conflict = None;
    h.delegate = Status::Failed;
    let ended = step(&waiting.change, &f, &h, at(62), &LIMITS);
    assert_eq!(ended.decision, Decision::Wait { until: None });
    assert_eq!(ended.change.state, State::Producing { requested: false });
    assert_eq!(ended.change.early, cancelled.change.early);
    f.pending = Box::new([]);
    let replacement = step(&ended.change, &f, &h, at(63), &LIMITS);
    assert_eq!(replacement.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(replacement.change.since, at(63));
}

#[test]
fn a_failed_early_producer_holds_nothing_and_the_next_waits_for_the_dependencies() {
    let c = change(State::Producing { requested: false });
    let mut f =
        pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Change { checked: Some(HEAD), kept: false } }]));
    let started = decide(&c, &f, &heard());
    f.branch = Some(NEW);
    let h = Heard { delegate: Status::Failed, ..heard() };
    let failed = decide(&started.change, &f, &h);
    assert_eq!(failed.decision, Decision::Wait { until: None });
    assert_eq!(failed.change.early, Early::Spent(Box::new([StartedFrom { task: 11, head: HEAD }])));
    assert_eq!(failed.change.state, State::Producing { requested: false });
    let waiting = step(&failed.change, &f, &h, at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    f.pending = Box::new([]);
    let replacement = step(&waiting.change, &f, &h, at(61), &LIMITS);
    assert_eq!(replacement.decision, Decision::Delegate(Delegate::Produce));
    assert_eq!(replacement.change.since, at(61));
    assert_eq!(replacement.change.early, failed.change.early);
    assert_eq!(
        step(&replacement.change, &f, &heard(), at(62), &LIMITS).decision,
        Decision::Wait { until: Some(at(91)) }
    );
    let failed = step(&replacement.change, &f, &h, at(63), &LIMITS);
    assert_eq!(failed.decision, Decision::Hold(Cause::Failed));
    assert_eq!(
        failed.change.state,
        State::Held {
            was: Box::new(State::Producing { requested: true }),
            hold: crate::Hold::new(Cause::Failed, at(63))
        }
    );
}

#[test]
fn a_change_never_starts_early_twice() {
    let mut c = change(State::Producing { requested: false });
    c.early = Early::Spent(Box::new([StartedFrom { task: 11, head: HEAD }]));
    let f =
        pending_facts(Box::new([Pending { task: 11, kind: PendingKind::Change { checked: Some(NEW), kept: false } }]));
    let waiting = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(waiting.decision, Decision::Wait { until: None });
    assert_eq!(waiting.change.state, State::Producing { requested: false });
    assert_eq!(waiting.change.early, c.early);
}

fn updating_change() -> Change {
    let mut c = change(State::Updating { from: HEAD, base: BASE, ready_since: at(0) });
    c.updates = 1;
    c.clean = Box::new([MERGE]);
    c
}

#[test]
fn an_update_let_go_updates_again_where_its_head_is_behind() {
    let c = updating_change();
    let mut f = facts();
    f.contains_base = Status::Failed;
    f.base_tip = NEW;
    let next = decide(&c, &f, &heard());
    assert_eq!(next.decision, Decision::Effect(Effect::Update { head: HEAD, base: NEW }));
    assert_eq!(next.change.updates, 2);
    assert_eq!(next.change.state, State::Updating { from: HEAD, base: NEW, ready_since: at(0) });
    assert_eq!(next.change.since, at(1));
}

#[test]
fn an_update_let_go_holds_updates_at_its_bound() {
    let mut c = updating_change();
    c.updates = LIMITS.updates;
    let mut f = facts();
    f.contains_base = Status::Failed;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Hold(Cause::Updates));
}

#[test]
fn an_update_let_go_goes_on_where_its_head_holds_the_base() {
    let c = updating_change();
    let next = decide(&c, &facts(), &heard());
    assert_eq!(next.change.state, State::Checking { head: HEAD });
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.change.clean, c.clean);
    assert_eq!(next.change.last_head, Some(HEAD));
    assert_eq!(next.change.since, at(1));
    assert_eq!(next.change.updates, 1);
}

#[test]
fn an_update_let_go_takes_a_moved_head_holding_the_base() {
    let mut c = updating_change();
    let mut f = facts();
    f.branch = Some(NEW);
    for tip in [BASE, MERGE] {
        f.base_tip = tip;
        let next = decide(&c, &f, &heard());
        assert_eq!(next.change.state, State::Checking { head: NEW });
    }
    let next = decide(&c, &f, &heard());
    assert_eq!(next, decide(&c, &f, &Heard { effect: EffectResult::Made, ..heard() }));
    assert_eq!(next.change.state, State::Checking { head: NEW });
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.change.clean.as_ref(), &[MERGE, HEAD]);
    assert_eq!(next.change.last_head, Some(NEW));
    assert_eq!(next.change.since, at(1));
    c.clean = Box::new([MERGE; 4]);
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Hold(Cause::Updates));
}

#[test]
fn an_update_let_go_holds_a_moved_head_not_holding_the_base() {
    let mut f = facts();
    f.branch = Some(NEW);
    f.contains_base = Status::Failed;
    f.drift = Some(Cause::BranchMoved);
    assert_eq!(decide(&updating_change(), &f, &heard()).decision, Decision::Hold(Cause::BranchMoved));
}

#[test]
fn an_update_let_go_waits_on_what_it_cannot_read() {
    let c = updating_change();
    for (branch, contains_base) in [
        (None, Status::Passed),
        (None, Status::Failed),
        (Some(HEAD), Status::Unknown),
        (Some(HEAD), Status::Pending),
        (Some(NEW), Status::Unknown),
        (Some(NEW), Status::Pending),
    ] {
        let f = Facts { branch, contains_base, ..facts() };
        let next = decide(&c, &f, &heard());
        assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
        assert_eq!(next.change, c);
        assert_eq!(step(&c, &f, &heard(), at(31), &LIMITS).decision, Decision::Hold(Cause::Stalled));
    }
}

#[test]
fn a_released_failed_update_decides_again() {
    let mut c = updating_change();
    c.updates = LIMITS.updates - 1;
    c.state = State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Failed, Wall::EPOCH) };
    let f = Facts { contains_base: Status::Failed, ..facts() };
    let lifted = released(&c, at(1));
    let resumed = decide(&lifted, &f, &heard());
    assert_eq!(resumed.decision, Decision::None);
    let next = decide(&resumed.change, &f, &heard());
    assert_eq!(next.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    assert_eq!(next.change.updates, LIMITS.updates);
}

#[test]
fn every_forge_wait_reaches_its_stall_without_refreshing_since() {
    let updating = State::Updating { from: HEAD, base: BASE, ready_since: at(0) };
    let mut unknown = facts();
    unknown.contains_base = Status::Unknown;
    let mut writer = facts();
    writer.writer_taken = true;
    let mut ci = facts();
    ci.ci.status = Status::Pending;
    let mut settling = facts();
    settling.mergeable = Status::Pending;
    settling.first = true;
    settling.settling = Some(at(60));
    for (state, f, effect) in [
        (updating.clone(), facts(), EffectResult::Pending),
        (updating.clone(), facts(), EffectResult::Made),
        (updating, unknown, EffectResult::None),
        (State::Checking { head: HEAD }, writer.clone(), EffectResult::None),
        (State::Ready { head: HEAD, ready_since: at(0) }, writer.clone(), EffectResult::None),
        (State::WaitingProducer { base: BASE }, writer, EffectResult::None),
        (State::Landing { head: HEAD }, facts(), EffectResult::Pending),
        (State::Checking { head: HEAD }, ci, EffectResult::None),
        (State::First { head: HEAD, ready_since: at(0) }, settling, EffectResult::None),
    ] {
        let c = change(state);
        let h = Heard { effect, ..heard() };
        let next = step(&c, &f, &h, at(29), &LIMITS);
        assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) }, "{:?}", c.state);
        assert_eq!(next.change.since, at(0));
        for now in [30, 31, 61] {
            let next = step(&c, &f, &h, at(now), &LIMITS);
            assert_eq!(next.decision, Decision::Hold(Cause::Stalled), "{:?} at {now}", c.state);
            assert_eq!(
                next.change.state,
                State::Held { was: Box::new(c.state.clone()), hold: crate::Hold::new(Cause::Stalled, at(now)) }
            );
        }
    }
}

#[test]
fn an_update_outstanding_still_waits() {
    let c = updating_change();
    let f = Facts { contains_base: Status::Failed, ..facts() };
    let next = decide(&c, &f, &Heard { effect: EffectResult::Pending, ..heard() });
    assert_eq!(next.decision, Decision::Wait { until: Some(at(30)) });
    assert_eq!(next.change, c);
}

mod close;

fn ci_phases() -> [State; 3] {
    [
        State::Checking { head: HEAD },
        State::Gating { head: HEAD, asked: Box::new([11]) },
        State::CancellingGates { head: HEAD },
    ]
}

fn red_ci(fault: crate::Fault) -> Facts {
    let mut f = facts();
    f.ci.status = Status::Failed;
    f.fault = fault;
    f
}

#[test]
fn runner_faults_run_again_within_the_head_bound() {
    let f = red_ci(crate::Fault::Runner { reruns: 0 });
    for state in ci_phases() {
        for clean in [false, true] {
            let mut c = change(state.clone());
            c.owns_turn = true;
            if clean {
                c.clean = Box::new([BASE]);
            }
            let mut f = f.clone();
            f.gates = Box::new([GateReport { revision: 0, number: 11, head: HEAD, status: Status::Passed }]);
            let pending = step(&c, &f, &Heard { effect: EffectResult::Pending, ..heard() }, at(5), &LIMITS);
            assert_eq!(pending.change, c);
            assert_eq!(pending.decision, Decision::Wait { until: Some(at(30)) });
            let next = step(&c, &f, &heard(), at(5), &LIMITS);
            let expected = Change { since: at(5), ..c };
            assert_eq!(next.change, expected);
            assert_eq!(next.decision, Decision::Effect(Effect::Rerun { head: HEAD }));
            f.ci.status = Status::Pending;
            f.fault = crate::Fault::Change;
            let waiting = step(&next.change, &f, &Heard { effect: EffectResult::Made, ..heard() }, at(6), &LIMITS);
            assert_eq!(waiting.change, next.change);
            assert_eq!(waiting.decision, Decision::Wait { until: Some(at(35)) });
        }
    }
}

#[test]
fn runner_ci_with_a_live_gate_reruns_without_cancelling() {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([11]) });
    c.owns_turn = true;
    let f = Facts { live_gate: Some(HEAD), ..red_ci(crate::Fault::Runner { reruns: 0 }) };
    let next = decide(&c, &f, &heard());
    assert_eq!(next.decision, Decision::Effect(Effect::Rerun { head: HEAD }));
    assert_eq!(next.change.state, c.state);
    assert!(next.change.owns_turn);
}

#[test]
fn exhausted_runner_reruns_hold_without_spending_a_repair() {
    const SPENT_REPAIRS: u32 = 1;
    for state in ci_phases() {
        let c = Change { repairs: SPENT_REPAIRS, owns_turn: true, ..change(state.clone()) };
        for bound in [0, LIMITS.reruns] {
            for (live_gate, clean) in [(None, Box::<[[u8; 32]]>::from([])), (Some(HEAD), Box::from([BASE]))] {
                let c = Change { clean, ..c.clone() };
                let f = Facts { live_gate, ..red_ci(crate::Fault::Runner { reruns: bound }) };
                let next = step(&c, &f, &heard(), at(5), &Limits { reruns: bound, ..LIMITS });
                assert_eq!(next.decision, Decision::Hold(Cause::Runner), "{state:?}");
                assert_eq!(
                    next.change,
                    Change {
                        owns_turn: false,
                        state: State::Held {
                            was: Box::new(state.clone()),
                            hold: crate::Hold::new(Cause::Runner, at(5))
                        },
                        ..c.clone()
                    }
                );
                assert_eq!(released(&next.change, at(6)).repairs, SPENT_REPAIRS);
            }
        }
    }
}

#[test]
fn a_workflow_ci_failure_still_asks_for_its_repair() {
    let mut f = red_ci(crate::Fault::Change);
    for state in ci_phases() {
        for (clean, why) in [(Box::<[[u8; 32]]>::from([]), Repair::Ci), (Box::from([BASE]), Repair::Semantic)] {
            let c = Change { clean, ..change(state.clone()) };
            assert_eq!(decide(&c, &f, &heard()).decision, Decision::Delegate(Delegate::Repair(why)), "{state:?}");
        }
    }
    f.live_gate = Some(HEAD);
    let gating = change(State::Gating { head: HEAD, asked: Box::new([11]) });
    assert_eq!(decide(&gating, &f, &heard()).decision, Decision::CancelGates { head: HEAD });
}

#[test]
fn a_green_head_ends_the_runner_hold() {
    for state in ci_phases() {
        let c =
            change(State::Held { was: Box::new(state.clone()), hold: crate::Hold::new(Cause::Runner, Wall::EPOCH) });
        let next = decide(&c, &facts(), &heard());
        assert_eq!(next.decision, Decision::EndHold, "{state:?}");
        // Re-enter gating at the same checked head, with its asks cleared.
        let expected = if let State::Gating { head, .. } = state {
            State::Gating { head, asked: Box::new([]) }
        } else {
            state.clone()
        };
        assert_eq!(next.change.state, expected, "{state:?}");
    }
}

#[test]
fn temper_dir_is_a_gate_for_both_ways_and_only_the_queue_updates() {
    use crate::{TemperDir, Way};
    let since = at(0);
    let mut f = facts();
    let mut c = change(State::First { head: HEAD, ready_since: since });
    c.owns_turn = true;
    f.temper_dir = TemperDir::Update;
    f.contains_base = Status::Failed;
    assert_eq!(decide(&c, &f, &heard()).decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    for (way, state) in [
        (Way::Queue, State::First { head: HEAD, ready_since: since }),
        (Way::Turn, State::Gating { head: HEAD, asked: Box::new([]) }),
    ] {
        let mut c = change(state);
        c.way = way;
        f.contains_base = Status::Passed;
        f.temper_dir = TemperDir::Pending;
        let pending = decide(&c, &f, &heard());
        assert!(matches!(pending.decision, Decision::Wait { .. }));
        assert_eq!(pending.change.repairs, 0);
        f.temper_dir = TemperDir::Fault { head: HEAD };
        let why = Repair::TemperDir { head: HEAD };
        let faulted = decide(&c, &f, &heard());
        assert_eq!(faulted.decision, Decision::Delegate(Delegate::Repair(why.clone())));
        assert_eq!(faulted.change.repairs, 1);
        assert!(!why.ci());
        f.temper_dir = TemperDir::Passed;
        let expected = match way {
            Way::Queue => Decision::Effect(Effect::Merge { head: HEAD, base: BASE }),
            Way::Turn => Decision::Ready,
        };
        assert_eq!(decide(&c, &f, &heard()).decision, expected);
    }
}

#[test]
fn copy_repair_waits_for_the_holder_and_returns_to_the_same_failure() {
    let holder = 41;
    let state = State::WaitingCopy { holder, head: HEAD, why: Repair::Ci };
    let red =
        Facts { copy_holder: Some(holder), failed_checks: 2, ci: Ci { head: HEAD, status: Status::Failed }, ..facts() };
    let red_hold = decide(&change(State::Checking { head: HEAD }), &red, &heard());
    assert_eq!(red_hold.decision, Decision::Hold(Cause::Copy { holder }));
    let State::Held { was, hold } = &red_hold.change.state else { panic!("copy hold") };
    assert_eq!(**was, state);
    assert_eq!(hold.words.as_ref(), b"2 checks failed at 010101010101: task 41 repairs it");
    let wait = released(&red_hold.change, at(4));
    assert_eq!(wait.state, state);
    assert_eq!(decide(&wait, &red, &heard()).decision, Decision::Wait { until: None });
    assert_eq!(wait.repairs, 0);
    let ended = Facts { copy_holder: None, ..red };
    let reading = decide(&wait, &ended, &heard()).change;
    assert_eq!(decide(&reading, &ended, &heard()).decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
}

#[test]
fn copy_holds_a_counted_review_without_turning_runner_faults_into_repairs() {
    let holder = 41;
    let f = Facts { copy_holder: Some(holder), ..facts() };
    let review = Heard { review_request: Some(HEAD), ..heard() };
    let outcome = decide(&change(State::Queued { head: HEAD, ready_since: at(1) }), &f, &review);
    assert_eq!(outcome.decision, Decision::Hold(Cause::Copy { holder }));
    let State::Held { hold, .. } = outcome.change.state else { panic!("review hold") };
    assert!(hold.words.starts_with(b"Review requested changes at "));
    let red = Facts {
        ci: Ci { head: HEAD, status: Status::Failed },
        fault: crate::Fault::Runner { reruns: 0 },
        rerun: true,
        ..f
    };
    assert_eq!(
        decide(&change(State::Checking { head: HEAD }), &red, &heard()).decision,
        Decision::Effect(Effect::Rerun { head: HEAD })
    );
}

mod capped_reviews;
