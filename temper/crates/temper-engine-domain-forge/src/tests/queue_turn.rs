//! A queue's exclusive turn and same-step handoff.
use super::*;
use crate::tests::{adopted, domain, env, fixtures, outputs, standing};
use skein_lib::Wall;

#[path = "queue_turn/green.rs"]
mod green;
#[path = "queue_turn/kept.rs"]
mod kept;

const OWNER: u64 = fixtures::CHANGE;
const SECOND: u64 = OWNER + 1;
const HEAD: [u8; 32] = fixtures::HEAD;
const BASE: [u8; 32] = fixtures::BASE;
const SINCE: Wall = Wall::from_nanos(95_000_000_000);
const REVIEW: u64 = 7;
const REVIEWER: u64 = 60;

fn gate() -> change::Gate {
    change::Gate {
        number: REVIEW,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: false,
    }
}

fn first() -> change::State {
    change::State::First { head: HEAD, ready_since: SINCE }
}
fn updating() -> change::State {
    change::State::Updating { from: HEAD, base: BASE, ready_since: SINCE }
}
fn gating() -> change::State {
    change::State::Gating { head: HEAD, asked: Box::new([]) }
}
fn changes_setup(state: change::State, second_since: Wall) -> Domain {
    let mut d = domain();
    d.repositories.insert(fixtures::opening_row().repository, Box::new(adopted())).unwrap();
    standing::without_standing_gate(&mut d, 5);
    for (task, priority, since) in [(OWNER, 9_i32, SINCE), (SECOND, 1_i32, second_since)] {
        let mut row = fixtures::opening_row();
        row.task = task;
        row.change.task = task;
        row.priority = priority;
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.delegate_status = change::Status::Unknown;
        row.pull = Some(1);
        row.change.ready_since = Some(since);
        row.change.owns_turn = task == OWNER;
        row.change.state =
            if task == OWNER { state.clone() } else { change::State::Queued { head: HEAD, ready_since: since } };
        d.changes.insert(task, row).unwrap();
    }
    d
}
pub(super) fn pending(task: u64) -> PendingStep {
    PendingStep {
        progress: List::uncapped(),
        task,
        entry: 100,
        follow_tree: List::with_capacity(env().limits.key_entries),
        stage: StepStage::Reviews(1),
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Unknown,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
        branch: Some(HEAD),
        source_tip: None,
        final_repair: None,
        adopts_drift: false,
        branch_fresh: true,
        drift: None,
        behind: None,
        base_tip: Some(BASE),
        base_read: Some(BASE),
        review_base: None,
        close_landing: None,
        land: None,
        land_upstream: None,
        pull: Some(fixtures::open_pull()),
        pull_ci: true,
        ci: change::Status::Passed,
        failed: crate::change_ci::Failed::new(Box::new([])),
        stall: None,
        execution: None,
        base_ci: change::Status::Passed,
        contains_base: change::Status::Passed,
        contains_head: change::Status::Failed,
        contains_catch_up: change::Status::Unknown,
        reviews: Box::new([]),
        reviews_complete: true,
        walked: None,
        temper_dir: temper_dir::Check::new(),
        woken: false,
        released_gather: false,
        retry_at: None,
        read: None,
    }
}
fn follower_facts(d: &Domain) -> change::Facts {
    change_facts(d, &env(), d.changes.get(&SECOND).unwrap(), &pending(SECOND), BASE)
}

#[test]
fn change_facts_take_the_projects_held_wait_or_cleared_without_landing() {
    use change::Wait;
    let mut d = changes_setup(first(), SINCE);
    assert_eq!(d.after_landing(5).unwrap().wait, Wait::Cleared);
    assert_eq!(follower_facts(&d).wait, Wait::Cleared);
    outputs(
        &mut d,
        Event::Restore { record: crate::tests::ci_start::project_file::home_file(b"[landing]\nwait = 'landed'\n") },
    );
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(d.after_landing(5).unwrap().wait, Wait::Landed);
    assert_eq!(follower_facts(&d).wait, Wait::Landed);
    d.repositories.get_mut(&fixtures::opening_row().repository).unwrap().project = 6;
    assert_eq!(d.after_landing(6).unwrap().wait, Wait::Cleared);
    assert_eq!(follower_facts(&d).wait, Wait::Cleared);
}

#[test]
fn a_drift_hold_carries_the_branch_read_that_decided_it() {
    let mut d = changes_setup(change::State::Opening { requested: true }, SINCE);
    let mut read = pending(OWNER);
    let observed = [5; 32];
    read.branch = Some(observed);
    let env = env();
    let mut out = Queue::uncapped();
    let row = d.change(OWNER).unwrap();
    let name = writes::branch(&env.limits, row.repository, &row.branch).unwrap();
    d.writes
        .insert(
            name.clone(),
            crate::Writes {
                name,
                head: Some(HEAD),
                next: 2,
                entries: Box::new([crate::Written {
                    delivery: None,
                    copy: None,
                    order: 1,
                    sender: crate::Sender::Attempt { task: 412, attempt: 2 },
                    operation: crate::writes::Operation::Push { before: None, after: HEAD },
                    state: crate::WriteState::Confirmed,
                }]),
            },
        )
        .unwrap();
    let verdict = change_reads::branch(&mut d, &env, &read, &mut out);
    assert!(change_reads::keep(&mut d, &env, &mut read, verdict, &mut out));
    decide_step(&mut d, &env, read, Budgets::On, &mut out);
    let mut carried = None;
    while let Some(request) = out.pop() {
        if let Request::ChangeDecision {
            decision: change::Decision::Hold(change::Cause::BranchMoved), evidence, ..
        } = request
        {
            carried = evidence;
        }
    }
    let evidence = carried.expect("the held step carries its deciding read");
    assert_eq!(evidence.head, Some(observed));
    assert_eq!(evidence.nearest_write, Some(1));
    assert_eq!(d.change(OWNER).expect("held change").change.last_head, Some(HEAD));
}

#[test]
fn a_change_waits_for_the_records_update_readback_before_using_a_new_head() {
    let mut d = changes_setup(updating(), SINCE);
    fixtures::connect(&mut d);
    let row = d.change(OWNER).unwrap();
    let env = env();
    let name = writes::branch(&env.limits, row.repository, &row.branch).unwrap();
    let mut out = Queue::uncapped();
    let observed = [5; 32];
    d.writes
        .insert(
            name.clone(),
            crate::Writes {
                name,
                head: Some(HEAD),
                next: 2,
                entries: Box::new([crate::Written {
                    delivery: None,
                    copy: None,
                    order: 1,
                    sender: crate::Sender::Entry { task: OWNER, entry: 1 },
                    operation: crate::writes::Operation::Update { pull: 1, before: HEAD, base: BASE, after: None },
                    state: crate::WriteState::Uncertain,
                }]),
            },
        )
        .unwrap();
    let mut read = pending(OWNER);
    read.stage = StepStage::Branch;
    let owner = Token::new(100);
    d.steps.insert(owner, read).unwrap();
    step_read(&mut d, &env, owner, Ok(skein_forge::api::Answer::Commit(observed)), &mut out);
    let mut waiting = false;
    for request in &out {
        if let Request::ChangeDecision { task: OWNER, decision: change::Decision::Wait { until: Some(_) }, .. } =
            request
        {
            waiting = true;
        }
    }
    assert!(waiting, "{out:?}");
    assert!(!d.steps.contains_key(&owner), "no later reads until the record finishes the readback");
    assert_eq!(d.change(OWNER).unwrap().change.state, updating());
}

#[test]
fn a_withheld_merge_observation_follows_the_last_decision_and_the_rows_end() {
    let mut d = changes_setup(first(), SINCE);
    d.hold_landings(true);
    assert!(!d.inspection_merge_withheld(OWNER));
    let mut out = Queue::uncapped();
    decide_step(&mut d, &env(), pending(OWNER), Budgets::On, &mut out);
    assert!(d.inspection_merge_withheld(OWNER));
    assert_eq!(d.change(OWNER).unwrap().change.state, first());
    let mut waits_for_restart = false;
    for request in &out {
        if let Request::ChangeDecision { task: OWNER, decision: change::Decision::Wait { until: None }, .. } = request {
            waits_for_restart = true;
        }
    }
    assert!(waits_for_restart);
    assert!(d.entries.is_empty(), "the observation makes no write");

    let mut unknown = pending(OWNER);
    unknown.contains_base = change::Status::Unknown;
    decide_step(&mut d, &env(), unknown, Budgets::On, &mut Queue::uncapped());
    assert!(!d.inspection_merge_withheld(OWNER), "a forge wait is not withheld by the operator");
    assert_eq!(d.change(OWNER).unwrap().change.state, first());

    decide_step(&mut d, &env(), pending(OWNER), Budgets::On, &mut Queue::uncapped());
    assert!(d.inspection_merge_withheld(OWNER));
    end_change(&mut d, &env(), OWNER, &mut Queue::uncapped());
    assert!(d.change(OWNER).unwrap().terminal());
    assert!(!d.inspection_merge_withheld(OWNER), "an ended row keeps no observation");

    let mut d = changes_setup(first(), SINCE);
    d.hold_landings(true);
    decide_step(&mut d, &env(), pending(OWNER), Budgets::On, &mut Queue::uncapped());
    assert!(d.inspection_merge_withheld(OWNER));
    room::drop_released(&mut d, OWNER, false, &mut Queue::uncapped());
    assert!(d.change(OWNER).is_none());
    assert!(!d.inspection_merge_withheld(OWNER), "a removed row keeps no observation");
}

#[test]
fn a_merge_withheld_by_the_operator_reports_no_bound() {
    use crate::tests::step_wait;
    use jig_domain_core_vocabulary::waits::{ReportedBound, Unbounded};
    use temper_client_protocol_wire::waits as code;
    let mut d = changes_setup(first(), SINCE);
    fixtures::connect(&mut d);
    d.hold_landings(true);
    let mut out = Queue::uncapped();
    decide_step(&mut d, &env(), pending(OWNER), Budgets::On, &mut out);
    crate::waits::report(&mut d, &env(), OWNER, &mut out);
    let mut report = None;
    for request in &out {
        if let Request::Waits { task: OWNER, waits } = request {
            assert!(report.replace(waits.as_slice()).is_none(), "one operator wait report");
        }
    }
    assert_eq!(
        report,
        Some(
            [step_wait(code::CHANGE_FIRST, env().wall, ReportedBound::None(Unbounded::OperatorHold), &[],)].as_slice()
        )
    );
}

#[test]
fn a_turn_is_exclusive_through_update_checks_gates_and_merge() {
    for (state, second_since) in [
        (first(), SINCE),
        (updating(), SINCE),
        (change::State::Checking { head: HEAD }, SINCE),
        (gating(), SINCE),
        (change::State::Landing { head: HEAD }, SINCE),
        (updating(), Wall::EPOCH),
    ] {
        let mut d = changes_setup(state.clone(), second_since);
        assert!(!follower_facts(&d).first, "{state:?}, follower since {second_since:?}");
        decide_step(&mut d, &env(), pending(SECOND), Budgets::On, &mut Queue::uncapped());
        let follower = d.changes.get(&SECOND).unwrap();
        assert_eq!(follower.change.state, change::State::Queued { head: HEAD, ready_since: second_since });
        assert!(!follower.change.owns_turn);
        let view = d.changes_view(5, env().wall, &env().limits).unwrap();
        assert_eq!(view.queues[0].changes[0].task, OWNER, "the owner is shown first at {state:?}");
    }
}

#[test]
fn stale_turn_flags_do_not_block_the_queue_and_base_repairs_go_first() {
    for (state, ending) in [
        (
            change::State::Held {
                was: Box::new(updating()),
                hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
            },
            None,
        ),
        (change::State::Ended, None),
        (change::State::NoChange { words: Box::new([]) }, None),
        (change::State::CancellingGates { head: HEAD }, None),
        (change::State::Resolving { requested: true, base: BASE }, None),
        (updating(), Some(crate::Ending::Cancelled)),
    ] {
        let mut d = changes_setup(state.clone(), SINCE);
        d.changes.get_mut(&OWNER).unwrap().ending = ending;
        assert!(follower_facts(&d).first, "stale flag at {state:?}");
    }
    let mut d = changes_setup(updating(), SINCE);
    d.changes.get_mut(&SECOND).unwrap().base_repair = true;
    assert!(follower_facts(&d).first, "a ready repair of the branch's CI precedes its owner");
    assert!(d.changes.get(&OWNER).unwrap().change.owns_turn, "the owner keeps its turn for after the repair");
    let view = d.changes_view(5, env().wall, &env().limits).unwrap();
    assert_eq!([view.queues[0].changes[0].task, view.queues[0].changes[1].task], [SECOND, OWNER]);
}

#[test]
fn entering_checking_arms_the_first_execution_reading() {
    let mut d = changes_setup(change::State::Opening { requested: true }, SINCE);
    let mut e = env();
    e.limits.change_policy.stall = Duration::from_secs(1800);
    let mut read = pending(OWNER);
    read.ci = change::Status::Pending;
    let mut out = Queue::uncapped();
    decide_step(&mut d, &e, read, Budgets::On, &mut out);
    assert_eq!(d.change(OWNER).unwrap().change.state, change::State::Checking { head: HEAD });
    assert_eq!(d.change(OWNER).unwrap().change.clock, None, "the gather began at opening");
    let until = e.wall;
    let mut scheduled = false;
    for request in &out {
        scheduled |= *request
            == Request::ChangeDecision {
                task: OWNER,
                decision: change::Decision::Wait { until: Some(until) },
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            };
    }
    assert!(scheduled, "first reading within poll_max: {out:?}");
}

#[test]
fn waiting_for_a_runner_keeps_the_turn_until_running_reaches_the_stall() {
    use skein_forge::api::{self, RunState};
    let mut d = changes_setup(change::State::Checking { head: HEAD }, SINCE);
    let mut e = env();
    let link = api::JobAttempt { head: HEAD, run: 7, job: 41, attempt: 2 };
    for (elapsed, state, held) in [
        (Duration::ZERO, RunState::Waiting, false),
        (e.limits.change_policy.stall.saturating_add(Duration::from_secs(1)), RunState::Waiting, false),
        (Duration::ZERO, RunState::Running, false),
        (e.limits.change_policy.stall.saturating_add(Duration::from_secs(1)), RunState::Running, true),
    ] {
        e.wall = Wall::from_nanos(e.wall.as_nanos().saturating_add(elapsed.as_nanos()));
        e.now = e.now.saturating_add(elapsed);
        let api::Answer::Checks(mut checks) = fixtures::checks(api::Check::Pending) else { panic!("checks") };
        checks[0].job = Some(link);
        let mut gather = crate::execution::Gather::new(checks);
        assert_eq!(gather.next(), Some(api::Read::Run { run: 7 }));
        let mut run = fixtures::failed_run(link, None);
        run.jobs[0].state = state;
        gather.answered(7, Ok(api::Answer::Run(run)));
        let mut p = pending(OWNER);
        p.ci = change::Status::Pending;
        p.execution = Some(gather);
        p.stall = Some(crate::stall::Report::checks(&[]));
        decide_step(&mut d, &e, p, Budgets::On, &mut Queue::uncapped());
        let owner = d.changes.get(&OWNER).unwrap();
        assert_eq!(owner.change.owns_turn, !held, "{state:?} at {:?}", e.wall);
        assert_eq!(follower_facts(&d).first, held);
        assert_eq!(d.procedure_wakes.contains_key(&SECOND), held, "wake_after_turn");
        if held {
            assert!(matches!(
                owner.change.state,
                change::State::Held { hold: change::Hold { cause: change::Cause::Stalled, .. }, .. }
            ));
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Leave {
    PolicyHold,
    DelegateRefused,
    CiCancelsGates,
    FailedCheck(change::Status),
    ReviewRequest(change::Status),
    ReviewFailed,
    Kept,
    Conflict(bool),
    LandedRead,
    LandedOutcome,
    Cancelled,
    NoChange,
    Ended,
    TaskEnding,
    Veto,
    ReviewVeto,
    AddedGate,
}

#[expect(clippy::too_many_lines, reason = "each queue exit supplies its own step facts")]
fn leave(d: &mut Domain, how: Leave) -> Queue<Request> {
    let mut p = pending(OWNER);
    let mut out = Queue::uncapped();
    match how {
        Leave::DelegateRefused | Leave::ReviewFailed => {
            let row = d.changes.get_mut(&OWNER).unwrap();
            row.delegate = Some((REVIEWER, change::Delegate::Gate { number: REVIEW, head: HEAD }));
            row.change.gates = Box::new([gate()]);
            row.change.state = change::State::Gating { head: HEAD, asked: Box::new([REVIEW]) };
            let event = if matches!(how, Leave::DelegateRefused) {
                Event::DelegateRefused { task: OWNER, child: REVIEWER }
            } else {
                Event::DelegateResult {
                    ended_at: None,
                    task: OWNER,
                    child: REVIEWER,
                    status: change::Status::Failed,
                    review_verdict: false,
                    no_change: false,
                    flake: false,
                    no_test: false,
                    failed: true,
                    lost: false,
                    cancelled: false,
                    words: Box::from(b"review failed".as_slice()),
                }
            };
            step(d, &env(), event, &mut out);
            return out;
        }
        Leave::Ended => {
            end_change(d, &env(), OWNER, &mut out);
            return out;
        }
        Leave::TaskEnding => {
            step(d, &env(), Event::ChangeEnding { task: OWNER, ending: crate::Ending::Cancelled }, &mut out);
            return out;
        }
        Leave::LandedOutcome => {
            outcome_facts(
                d,
                &env(),
                p.entry,
                OWNER,
                skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(BASE), found: false },
                &mut out,
            );
            return out;
        }
        Leave::Veto | Leave::ReviewVeto => {
            let clear = temper_dir::Tip::uncovered();
            d.temper_dir_probes.insert(OWNER, temper_dir::Probed::new(HEAD, BASE, clear, clear)).unwrap();
            let prior = d.changes.get(&OWNER).unwrap().change.clone();
            let entry = p.entry;
            decide_step(d, &env(), p, Budgets::On, &mut out);
            assert!(d.entries.contains_key(&entry), "there must be a merge to veto");
            veto_change(d, &env(), OWNER, entry, prior, matches!(how, Leave::Veto), &mut out);
            fixtures::assert_write_withdrawn(d, OWNER, entry);
            if matches!(how, Leave::ReviewVeto) {
                step(d, &env(), Event::ReviewRequested { task: OWNER, head: HEAD }, &mut out);
            }
            return out;
        }
        Leave::PolicyHold => {
            p.branch = Some([5; 32]);
            let verdict = change_reads::branch(d, &env(), &p, &mut out);
            assert!(change_reads::keep(d, &env(), &mut p, verdict, &mut out));
        }
        Leave::CiCancelsGates => {
            p.ci = change::Status::Failed;
            d.changes.get_mut(&OWNER).unwrap().delegate =
                Some((REVIEWER, change::Delegate::Gate { number: REVIEW, head: HEAD }));
        }
        Leave::FailedCheck(contains) => {
            p.ci = change::Status::Failed;
            p.contains_base = contains;
        }
        Leave::ReviewRequest(contains) => {
            p.contains_base = contains;
            d.review_requests.insert(OWNER, HEAD).unwrap();
        }
        Leave::Kept => p.kept = true,
        Leave::Conflict(merge_job) => {
            d.changes.get_mut(&OWNER).unwrap().effect = change::EffectResult::Conflict;
            if merge_job {
                d.merge_kind = Some((4096, 4096));
                assert!(d.project_landing(
                    5,
                    change::Way::Queue,
                    Box::new([]),
                    temper_engine_domain_forge_landing::Project::DEFAULT,
                    crate::AfterLanding {
                        wait: temper_engine_domain_forge_change::Wait::Cleared,
                        verdict: temper_engine_domain_forge_tiers::Settings {
                            retries: 2,
                            suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
                        },
                        bound: Duration::from_secs(7200),
                    }
                ));
                p.merge_job = true;
            }
        }
        Leave::LandedRead => p.pull.as_mut().unwrap().merged = Some(BASE),
        Leave::Cancelled => p.heard.cancelled = true,
        Leave::NoChange => p.contains_head = change::Status::Passed,
        Leave::AddedGate => {
            d.changes.get_mut(&OWNER).unwrap().change.gates = Box::new([gate()]);
        }
    }
    decide_step(d, &env(), p, Budgets::On, &mut out);
    if matches!(how, Leave::Conflict(true)) {
        // The merge job finds its hook in its checkout, without a forge read.
        assert!(step_owner(d, OWNER).is_none(), "no pending merge hooks read");
        let mut requested = false;
        for request in &out {
            requested |= *request
                == Request::ChangeDecision {
                    task: OWNER,
                    decision: change::Decision::Delegate(change::Delegate::Merge { base: BASE, from: Some(HEAD) }),
                    entry: None,
                    evidence: None,
                    close_at: None,
                    close_refusal: None,
                };
        }
        assert!(requested, "the conflict requests a merge job in the same step: {out:?}");
    }
    out
}

#[test]
fn leaving_the_queue_ends_the_turn_and_wakes_the_next() {
    for (state, how) in [
        (first(), Leave::PolicyHold),
        (gating(), Leave::DelegateRefused),
        (gating(), Leave::CiCancelsGates),
        (change::State::Checking { head: HEAD }, Leave::FailedCheck(change::Status::Passed)),
        (change::State::Checking { head: HEAD }, Leave::FailedCheck(change::Status::Failed)),
        (change::State::Checking { head: HEAD }, Leave::FailedCheck(change::Status::Pending)),
        (first(), Leave::ReviewRequest(change::Status::Passed)),
        (first(), Leave::ReviewRequest(change::Status::Failed)),
        (first(), Leave::ReviewRequest(change::Status::Pending)),
        (gating(), Leave::ReviewFailed),
        (updating(), Leave::Kept),
        (change::State::Checking { head: HEAD }, Leave::Kept),
        (gating(), Leave::Kept),
        (updating(), Leave::Conflict(false)),
        (updating(), Leave::Conflict(true)),
        (change::State::Landing { head: HEAD }, Leave::LandedRead),
        (change::State::Landing { head: HEAD }, Leave::LandedOutcome),
        (first(), Leave::Cancelled),
        (first(), Leave::NoChange),
        (updating(), Leave::Ended),
        (updating(), Leave::TaskEnding),
        (first(), Leave::Veto),
        (first(), Leave::ReviewVeto),
        (first(), Leave::AddedGate),
        (gating(), Leave::AddedGate),
    ] {
        let mut d = changes_setup(state.clone(), SINCE);
        let out = leave(&mut d, how);
        assert_queue_marks(&out, how);
        let owner = d.changes.get(&OWNER).unwrap();
        assert!(!owner.change.owns_turn, "{state:?} / {how:?}: {:?}", owner.change.state);
        assert!(follower_facts(&d).first, "{state:?} / {how:?}: the next is elected");
        assert!(d.procedure_wakes.contains_key(&SECOND), "{state:?} / {how:?}: same-step wake");
    }
}

#[test]
fn a_settled_turn_marks_the_project_queue() {
    for how in [Leave::LandedRead, Leave::LandedOutcome, Leave::Ended] {
        let mut d = changes_setup(change::State::Landing { head: HEAD }, SINCE);
        let out = leave(&mut d, how);
        assert_queue_marks(&out, how);
        // Later saves still mark the project's Changes document after ownership is cleared.
        let row = d.changes.get(&OWNER).unwrap().clone();
        let mut saved = Queue::uncapped();
        save_change(&mut d, &mut saved, row);
        assert_queue_marks(&saved, how);
    }
}

fn assert_queue_marks(out: &Queue<Request>, how: Leave) {
    let subjects = [crate::changes_subject(5), crate::APPROVALS_SUBJECT];
    for subject in subjects {
        let mut marked = false;
        for request in out {
            if let Request::Marked { tasks } = request {
                marked |= tasks.contains(&subject);
            }
        }
        assert!(marked, "{how:?}: turn settlement invalidates {subject}");
    }
}

#[test]
fn changes_document_keeps_the_first_while_it_updates() {
    let mut d = changes_setup(updating(), Wall::from_nanos(96_000_000_000));
    let owner = d.changes.get_mut(&OWNER).unwrap();
    owner.change.ready_since = None;
    owner.change.since = Wall::from_nanos(99_000_000_000);
    assert!(!follower_facts(&d).first);
    decide_step(&mut d, &env(), pending(SECOND), Budgets::On, &mut Queue::uncapped());
    assert!(matches!(d.changes.get(&SECOND).unwrap().change.state, change::State::Queued { .. }));
    let got = d.changes_view(5, env().wall, &env().limits).unwrap();
    let queue = &got.queues[0];
    assert_eq!(queue.changes.len(), 2);
    assert_eq!([queue.changes[0].task, queue.changes[1].task], [OWNER, SECOND]);
    assert_eq!(queue.changes[0].ready_since, SINCE);
    assert_eq!(queue.changes[0].checks_since, Some(Wall::from_nanos(99_000_000_000)));
    assert_eq!(queue.changes[1].checks_since, None);
}

/// A conflict takes the merge job where its kind is declared, its authority delegates to it and its spec has room.
#[test]
fn a_merge_job_needs_its_declared_kind_authority_and_spec_room() {
    let job = change::Delegate::Merge { base: BASE, from: Some(HEAD) };
    let resolution = change::Delegate::Resolve { base: BASE };
    for (kind, authority, expected) in [
        (Some(4096), true, &job),
        (None, true, &resolution),
        (Some(4096), false, &resolution),
        // The request alone, the commit pair and the hook's name, needs more than 64 bytes.
        (Some(64), true, &resolution),
    ] {
        let mut d = changes_setup(updating(), SINCE);
        d.changes.get_mut(&OWNER).unwrap().effect = change::EffectResult::Conflict;
        if let Some(bound) = kind {
            d.merge_kind = Some((bound, 4096));
        } else {
            d.merge_kind = None;
        }
        let mut p = pending(OWNER);
        p.merge_job = authority;
        let mut out = Queue::uncapped();
        decide_step(&mut d, &env(), p, Budgets::On, &mut out);
        let mut decided = List::uncapped();
        for request in &out {
            if let Request::ChangeDecision { decision: change::Decision::Delegate(delegate), .. } = request {
                decided.push(delegate.clone()).expect("room for test decisions");
            }
        }
        assert_eq!(decided.as_slice(), core::slice::from_ref(expected), "kind {kind:?}, authority {authority}");
    }
}
