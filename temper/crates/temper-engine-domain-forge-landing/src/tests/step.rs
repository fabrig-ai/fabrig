use crate::{
    Awaited, Decision, Facts, Fault, Flight, GateFacts, GateProof, Hold, Landing, Limits, Member, MemberFacts, Phase,
    Posted, Posting, Project, Proof, Repository, Status, Stepped, Verdict, step,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

mod judgement;
mod leaving;

const HEAD: [u8; 32] = [1; 32];
const MAIN: [u8; 32] = [2; 32];
const NEW: [u8; 32] = [3; 32];
const KEY: [u8; 32] = [4; 32];
const LIMITS: Limits = Limits { members: 6, gates: 4, tests_bytes: 0, poll: Duration::from_secs(5), write_attempts: 2 };
const PROJECT: Project = Project::DEFAULT;
fn at(seconds: u64) -> Wall {
    Wall::from_nanos(seconds.saturating_mul(1_000_000_000))
}
fn landing_of_one() -> Landing {
    Landing {
        last_left: None,
        searched: None,
        round: crate::Round::new(Box::from(b"temper/1/l61".as_slice())),

        task: 7,
        project: 9,
        phase: Phase::Waiting,
        preparation: 0,
        stale_proofs: 0,
        last_prepare: None,
        branch: Box::from(b"main".as_slice()),
        members: Box::new([Member {
            round: None,
            unit: 0,
            branch: Box::from(b"temper/1/l61".as_slice()),
            combined: None,
            settled: None,
            recorded: false,
            told: false,
            judging: false,
            leave_told: false,
            left: None,
            change: 8,
            repository: Repository { forge: 1, repository: 2 },
            pull: Some(10),
            head: None,
            base: None,
            candidate: None,
            gates: Box::new([GateProof { proof: Proof::Unkeyed, posted: Posted::Nothing, faults: 0 }]),
            asked: None,
            landed: None,
        }]),
    }
}
fn facts() -> Facts {
    Facts {
        opened: Some(10),
        opening: Status::Passed,
        push: None,
        round_pull: crate::RoundPull::Unread,
        merge_refused: false,
        train_holder: None,
        closed: Status::Unknown,
        preparation: crate::Preparation::Idle,
        members: Box::new([MemberFacts {
            failed: Box::new([None]),
            deleted: Status::Unknown,
            outcome: None,
            dependencies: Box::new([]),
            held: false,
            held_by: None,
            judgement: Status::Passed,
            judge_at_turn: false,
            refused: None,
            contained: Status::Failed,
            candidate: Some((HEAD, crate::Combine::Merge)),
            settled: None,
            preparation: crate::Preparation::Idle,
            record: Status::Unknown,
            ready: true,
            cancelled: false,
            head: HEAD,
            main: MAIN,
            contains_main: Status::Passed,
            contains_candidate: Status::Unknown,
            asked: false,
            merge: Status::Unknown,
            merged: None,
            gates: Box::new([GateFacts {
                retries: None,
                expired: None,
                run: 0,
                blocking: true,
                key: None,
                receipt: Status::Unknown,
                flight: Flight::None,
                posting: Status::Unknown,
            }]),
        }]),
        turn_free: false,
        released: false,
    }
}
pub(crate) fn decide(landing: &Landing, facts: &Facts) -> Stepped {
    step(landing, facts, &PROJECT, &LIMITS, at(10))
}
fn preparing() -> Landing {
    Landing { phase: Phase::Preparing, ..landing_of_one() }
}
fn proving(proof: Proof) -> Landing {
    let mut landing = decide(&preparing(), &facts()).landing;
    landing.members[0].gates[0].proof = proof;
    landing
}
fn keyed() -> Landing {
    proving(Proof::Keyed { key: KEY })
}
fn dispatched() -> Landing {
    let mut landing = proving(Proof::Dispatched { key: KEY, try_: 1 });
    landing.members[0].gates[0].posted = Posted::Pending;
    landing
}
fn turn() -> Landing {
    Landing { phase: Phase::Turn { at: at(4) }, ..proving(Proof::Passed { key: KEY }) }
}

fn close_round(landing: &Landing, f: &Facts) -> Stepped {
    let close = decide(landing, f);
    assert_eq!(close.decision, Decision::Close);
    let mut f = f.clone();
    f.closed = Status::Passed;
    let delete = decide(&close.landing, &f);
    if delete.decision == Decision::Finish {
        return delete;
    }
    assert_eq!(delete.decision, Decision::Delete { member: 0 });
    f.members[0].deleted = Status::Passed;
    decide(&delete.landing, &f)
}

#[test]
fn a_member_not_ready_waits() {
    let mut f = facts();
    f.members[0].ready = false;
    let next = decide(&landing_of_one(), &f);
    assert_eq!(next.decision, Decision::Wait { until: None, on: Awaited::Ready { member: 0 } });
    assert_eq!(next.landing.phase, Phase::Waiting);
}
#[test]
fn a_candidate_found_on_the_landing_branch_is_proved() {
    let next = decide(&preparing(), &facts());
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.landing.phase, Phase::Proving);
    assert_eq!(next.landing.preparation, 1);
    let member = &next.landing.members[0];
    assert_eq!((member.head, member.base, member.candidate), (Some(HEAD), Some(MAIN), Some(HEAD)));
    assert_eq!(member.gates[0].proof, Proof::Unkeyed);
}
#[test]
fn a_prepare_job_waits_and_its_branch_supplies_the_candidate() {
    let mut f = facts();
    f.members[0].candidate = None;
    let one = decide(&preparing(), &f);
    assert_eq!(one.decision, Decision::Prepare { member: 0, head: HEAD, main: MAIN });
    assert_eq!(one.landing.preparation, 1);
    f.preparation = crate::Preparation::Running;
    assert_eq!(decide(&one.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
    f.members[0].candidate = Some((NEW, crate::Combine::Merge));
    f.members[0].settled = Some(crate::Settlement { earlier: false, count: 0, files: Box::new([]), cut: false });
    let visible = decide(&one.landing, &f);
    assert_eq!(visible.decision, Decision::Wait { until: None, on: Awaited::Prepare });
    assert_eq!(visible.landing.members[0].candidate, None, "a live job can still report how it prepared the prefix");
    f.preparation = crate::Preparation::Idle;
    f.members[0].settled = None;
    let two = decide(&visible.landing, &f);
    assert_eq!(two.landing.members[0].candidate, Some(NEW));
    assert_eq!(two.landing.members[0].settled, None, "the job reported a clean combination");
    assert_eq!(two.landing.members[0].head, Some(HEAD));
    assert_eq!(two.landing.phase, Phase::Proving);
}
#[test]
fn an_unkeyed_gate_asks_for_its_key() {
    let next = decide(&proving(Proof::Unkeyed), &facts());
    assert_eq!(next.decision, Decision::Key { member: 0, gate: 0, candidate: HEAD });
    assert_eq!(next.landing.members[0].gates[0].proof, Proof::Unkeyed);
}
#[test]
fn a_passed_receipt_holds_with_no_dispatch_and_posts_received() {
    let mut f = facts();
    f.members[0].gates[0].key = Some(KEY);
    f.members[0].gates[0].receipt = Status::Passed;
    let next = decide(&proving(Proof::Unkeyed), &f);
    assert_eq!(next.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Received });
    assert_eq!(next.landing.members[0].gates[0].proof, Proof::Passed { key: KEY });
    assert_eq!(next.landing.members[0].gates[0].posted, Posted::Verdict);
    assert_eq!(decide(&next.landing, &f).decision, Decision::Proved);
}
#[test]
fn a_key_with_no_receipt_is_dispatched_then_posted_pending() {
    let one = decide(&keyed(), &facts());
    assert_eq!(one.decision, Decision::Dispatch { member: 0, gate: 0, key: KEY, try_: 1 });
    assert_eq!(one.landing.members[0].gates[0].proof, Proof::Dispatched { key: KEY, try_: 1 });
    let two = decide(&one.landing, &facts());
    assert_eq!(two.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Pending });
    assert_eq!(two.landing.members[0].gates[0].posted, Posted::Pending);
    assert_eq!(
        decide(&two.landing, &facts()).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Receipt { member: 0, gate: 0 } }
    );
}
#[test]
fn a_key_in_flight_for_another_landing_waits() {
    let mut f = facts();
    f.members[0].gates[0].flight = Flight::Other;
    let next = decide(&keyed(), &f);
    assert_eq!(next.decision, Decision::Wait { until: Some(at(15)), on: Awaited::Receipt { member: 0, gate: 0 } });
    assert_eq!(next.landing.members[0].gates[0].proof, Proof::Keyed { key: KEY });
}
#[test]
fn a_runners_fault_retries_up_to_gate_retries_then_holds() {
    let mut f = facts();
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::SetUp)) };
    let one = decide(&dispatched(), &f);
    assert_eq!(one.decision, Decision::Retry { member: 0, gate: 0, key: KEY, try_: 2 });
    assert_eq!(one.landing.members[0].gates[0].faults, 1);
    f.members[0].gates[0].flight = Flight::Mine { run: None };
    assert_eq!(
        decide(&one.landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Run { member: 0, gate: 0 } }
    );
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::Completion)) };
    let two = decide(&one.landing, &f);
    assert_eq!(two.decision, Decision::Retry { member: 0, gate: 0, key: KEY, try_: 3 });
    assert_eq!(two.landing.members[0].gates[0].faults, 2);
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::Lost)) };
    let three = decide(&two.landing, &f);
    assert_eq!(three.decision, Decision::Hold(Hold::Faults { member: 0, gate: 0 }));
    assert_eq!(
        three.landing.phase,
        Phase::Held { was: Box::new(Phase::Proving), why: Hold::Faults { member: 0, gate: 0 } }
    );
}
#[test]
fn a_cancelled_run_is_a_runner_fault_retried_up_to_gate_retries_then_held_without_repair() {
    let mut f = facts();
    let mut landing = dispatched();
    for faults in 1..=PROJECT.gate_retries {
        f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::Cancelled)) };
        let retried = decide(&landing, &f);
        assert_eq!(
            retried.decision,
            Decision::Retry { member: 0, gate: 0, key: KEY, try_: u16::try_from(faults).unwrap() + 1 }
        );
        assert_eq!(retried.landing.members[0].gates[0].faults, faults);
        f.members[0].gates[0].flight = Flight::Mine { run: None };
        landing = retried.landing;
    }
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::Cancelled)) };
    let held = decide(&landing, &f);
    assert_eq!(held.decision, Decision::Hold(Hold::Faults { member: 0, gate: 0 }));
    assert_eq!(held.landing.members[0].left, None, "a cancelled run repairs nobody");
    assert_eq!(held.landing.round.search, None);
    assert_eq!(held.landing.members[0].gates[0].faults, PROJECT.gate_retries, "the hold takes no further try");
}
#[test]
fn a_failed_receipt_repairs_its_member() {
    let mut f = facts();
    f.members[0].gates[0].receipt = Status::Failed;
    let one = decide(&dispatched(), &f);
    assert_eq!(one.decision, Decision::Leave { member: 0, why: crate::Leave::Failed { gate: 0, run: 0 } });
    assert_eq!(one.landing.members[0].gates[0].proof, Proof::Failed { key: KEY });
    let two = decide(&one.landing, &f);
    assert_eq!(two.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Ran { passed: false } });
    assert_eq!(decide(&two.landing, &f).decision, Decision::Close);
}

#[test]
fn a_failed_gate_posts_its_verdict_even_while_its_member_repairs() {
    let mut f = facts();
    f.members[0].gates[0].receipt = Status::Failed;
    let repair = decide(&dispatched(), &f);
    assert_eq!(repair.decision, Decision::Leave { member: 0, why: crate::Leave::Failed { gate: 0, run: 0 } });
    f.members[0].ready = false;
    f.members[0].gates[0].posting = Status::Pending;
    let waiting = decide(&repair.landing, &f);
    assert_eq!(waiting.landing.phase, Phase::Proving);
    assert_eq!(waiting.decision, Decision::Wait { until: None, on: Awaited::Post { member: 0, gate: 0 } });
    f.members[0].gates[0].posting = Status::Passed;
    let posted = decide(&waiting.landing, &f);
    assert_eq!(posted.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Ran { passed: false } });
    assert_eq!(posted.landing.phase, Phase::Proving);
    assert_eq!(posted.landing.members[0].candidate, Some(HEAD));
    assert_eq!(decide(&posted.landing, &f).decision, Decision::Close);
}

#[test]
fn a_main_that_moves_during_proof_is_checked_in_the_turn() {
    let mut f = facts();
    f.members[0].main = NEW;
    let proved = decide(&proving(Proof::Passed { key: KEY }), &f);
    assert_eq!(proved.decision, Decision::Proved);
    assert_eq!(proved.landing.members[0].base, Some(MAIN));
    f.turn_free = true;
    let owned = decide(&proved.landing, &f);
    assert_eq!(owned.landing.phase, Phase::Turn { at: at(10) });
    let stale = decide(&owned.landing, &f);
    let stale = close_round(&stale.landing, &f);
    assert_eq!(stale.decision, Decision::Stale);
    assert_eq!(stale.landing.stale_proofs, 1);
}

#[test]
fn a_repaired_head_does_not_erase_the_old_candidates_unposted_failure() {
    let mut f = facts();
    f.members[0].gates[0].receipt = Status::Failed;
    let repair = decide(&dispatched(), &f);
    f.members[0].head = NEW;
    f.members[0].gates[0].posting = Status::Pending;
    let pending = decide(&repair.landing, &f);
    assert_eq!(pending.decision, Decision::Wait { until: None, on: Awaited::Post { member: 0, gate: 0 } });
    assert_eq!(pending.landing.members[0].candidate, Some(HEAD));
    f.members[0].gates[0].posting = Status::Passed;
    let posted = decide(&pending.landing, &f);
    assert_eq!(posted.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Ran { passed: false } });
    assert_eq!(posted.landing.members[0].candidate, Some(HEAD));
    assert_eq!(decide(&posted.landing, &f).landing.round.ending, Some(crate::RoundEnd::Leave));
}
#[test]
fn a_member_back_to_repairing_takes_the_landing_back_to_waiting() {
    for phase in [Phase::Preparing, Phase::Proving] {
        let mut landing = keyed();
        landing.phase = phase;
        let mut f = facts();
        f.members[0].ready = false;
        let next = decide(&landing, &f);
        assert_eq!(next.landing.phase, Phase::Waiting);
        assert_eq!(next.landing.members, landing.members);
        f.members[0].ready = true;
        f.members[0].head = NEW;
        let ready = decide(&next.landing, &f);
        assert_eq!(ready.decision, Decision::Leave { member: 0, why: crate::Leave::HeadMoved { head: NEW } });
        assert_eq!(ready.landing.round.ending, Some(crate::RoundEnd::Leave));
        assert_eq!(ready.landing.members[0].candidate, Some(HEAD));
    }
}
#[test]
fn an_advisory_gate_holds_nothing() {
    let mut f = facts();
    f.members[0].gates[0].blocking = false;
    let one = decide(&keyed(), &f);
    assert_eq!(one.decision, Decision::Dispatch { member: 0, gate: 0, key: KEY, try_: 1 });
    let two = decide(&one.landing, &f);
    assert_eq!(two.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Pending });
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Running) };
    assert_eq!(decide(&two.landing, &f).decision, Decision::Proved);
    f.members[0].gates[0].receipt = Status::Failed;
    let failed = decide(&dispatched(), &f);
    assert_eq!(failed.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Ran { passed: false } });
    assert_eq!(decide(&failed.landing, &f).decision, Decision::Proved);
    f.members[0].gates[0].receipt = Status::Unknown;
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::Lost)) };
    let mut exhausted = dispatched();
    exhausted.members[0].gates[0].faults = PROJECT.gate_retries;
    assert_eq!(decide(&exhausted, &f).decision, Decision::Proved);
}
#[test]
fn every_blocking_gate_passed_proves_the_landing() {
    let next = decide(&proving(Proof::Passed { key: KEY }), &facts());
    assert_eq!(next.decision, Decision::Proved);
    assert_eq!(next.landing.phase, Phase::Proved { at: at(10) });
}
#[test]
fn a_proved_single_landing_waits_for_its_project_turn_holder() {
    let mut landing = Landing { phase: Phase::Proved { at: at(4) }, ..keyed() };
    landing.round.branch = Box::new([]);
    for free in [false, true] {
        let mut f = facts();
        f.turn_free = free;
        let next = decide(&landing, &f);
        if free {
            assert_eq!(next.landing.phase, Phase::Turn { at: at(4) });
            assert_eq!(next.decision, Decision::None);
        } else {
            assert_eq!(next.landing.phase, landing.phase);
            assert_eq!(next.decision, Decision::Wait { until: None, on: Awaited::Turn });
        }
    }
}
#[test]
fn the_turn_merges_at_the_candidate_then_tells_its_change_after_readback() {
    let landing = turn();
    let mut f = facts();
    let one = decide(&landing, &f);
    assert_eq!(one.decision, Decision::Merge { member: 0, candidate: HEAD });
    f.members[0].merge = Status::Passed;
    assert_eq!(decide(&one.landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
    f.members[0].main = HEAD;
    f.members[0].merged = Some(HEAD);
    let two = decide(&one.landing, &f);
    assert_eq!(two.decision, Decision::Landed { member: 0, prefix: HEAD });
    assert_eq!(two.landing.members[0].landed, Some(HEAD));
    assert_eq!(decide(&two.landing, &f).decision, Decision::Finish);
}
#[test]
fn a_main_moved_before_the_turns_merge_closes_before_preparing_again() {
    let landing = turn();
    let mut f = facts();
    f.members[0].main = NEW;
    let next = decide(&landing, &f);
    let next = close_round(&next.landing, &f);
    assert_eq!(next.decision, Decision::Stale);
    assert_eq!(next.landing.stale_proofs, 1);
    assert_eq!(next.landing.members[0].candidate, None);
}
#[test]
fn a_merged_member_lands_the_landing() {
    let mut f = facts();
    f.members[0].merged = Some(HEAD);
    f.members[0].main = HEAD;
    let told = decide(&turn(), &f);
    assert_eq!(told.decision, Decision::Landed { member: 0, prefix: HEAD });
    let next = decide(&told.landing, &f);
    assert_eq!(next.decision, Decision::Finish);
    assert_eq!(next.landing.phase, Phase::Landed);
    assert_eq!(next.landing.members[0].landed, Some(HEAD));
    assert_eq!(decide(&next.landing, &f).decision, Decision::Finish);
}
#[test]
fn a_cancelled_member_cancels_a_landing_of_one() {
    let mut f = facts();
    f.members[0].cancelled = true;
    let next = decide(&landing_of_one(), &f);
    assert_eq!(next.decision, Decision::Leave { member: 0, why: crate::Leave::Cancelled });
    assert_eq!(next.landing.members[0].change, 8, "the result retains the member's identity");
    f.members[0].deleted = Status::Passed;
    let ended = decide(&next.landing, &f);
    assert_eq!(ended.decision, Decision::Finish);
    assert_eq!(ended.landing.phase, Phase::Landed);
    assert!(ended.landing.members[0].landed.is_none());
}

#[test]
fn a_held_landing_waits_until_released() {
    let mut landing = dispatched();
    landing.members[0].gates[0].faults = 2;
    landing.phase = Phase::Held { was: Box::new(Phase::Proving), why: Hold::Faults { member: 0, gate: 0 } };
    assert_eq!(decide(&landing, &facts()).decision, Decision::Wait { until: None, on: Awaited::Release });
    let mut f = facts();
    f.released = true;
    let next = decide(&landing, &f);
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.landing.phase, Phase::Preparing);
    assert_eq!(next.landing.members[0].gates[0].faults, 0);
}
#[test]
fn a_claim_holds_the_current_phase_and_resumes_it_on_release() {
    let landing = dispatched();
    let why = Hold::Claimed { change: 8 };
    let held = crate::claim(landing.clone(), 8);
    assert_eq!(held.decision, Decision::Hold(why));
    assert_eq!(held.landing.phase, Phase::Held { was: Box::new(landing.phase.clone()), why });
    let held_again = crate::claim(held.landing, 8);
    assert_eq!(decide(&held_again.landing, &facts()).decision, Decision::Wait { until: None, on: Awaited::Release });
    let resumed = crate::held(held_again.landing, true, at(10));
    assert_eq!(resumed.decision, Decision::None);
    assert_eq!(resumed.landing, landing);
}
#[test]
fn current_runs_poll_and_wait_for_a_receipt_before_proving() {
    for run in [None, Some(Verdict::Running), Some(Verdict::Passed), Some(Verdict::Failed)] {
        let mut f = facts();
        f.members[0].gates[0].flight = Flight::Mine { run };
        let next = decide(&dispatched(), &f);
        assert_eq!(
            next.decision,
            Decision::Wait {
                until: Some(at(15)),
                on: if run == Some(Verdict::Passed) || run == Some(Verdict::Failed) {
                    Awaited::Receipt { member: 0, gate: 0 }
                } else {
                    Awaited::Run { member: 0, gate: 0 }
                }
            }
        );
        assert_eq!(next.landing.phase, Phase::Proving);
    }
}
#[test]
fn a_passed_run_posts_ran_after_the_pending_post_completes() {
    let mut f = facts();
    f.members[0].gates[0].receipt = Status::Passed;
    f.members[0].gates[0].posting = Status::Pending;
    let one = decide(&dispatched(), &f);
    assert_eq!(one.decision, Decision::Wait { until: None, on: Awaited::Post { member: 0, gate: 0 } });
    f.members[0].gates[0].posting = Status::Passed;
    let two = decide(&one.landing, &f);
    assert_eq!(two.decision, Decision::Post { member: 0, gate: 0, posting: Posting::Ran { passed: true } });
    assert_eq!(decide(&two.landing, &f).decision, Decision::Proved);
}
#[test]
fn a_cancelled_member_keeps_its_candidate_and_proofs_until_cleanup() {
    let landing = keyed();
    let mut f = facts();
    f.members[0].cancelled = true;
    let next = decide(&landing, &f);
    assert_eq!(next.decision, Decision::Leave { member: 0, why: crate::Leave::Cancelled });
    assert_eq!(next.landing.members[0].candidate, landing.members[0].candidate);
    assert_eq!(next.landing.members[0].gates, landing.members[0].gates);
    assert_eq!(next.landing.members[0].left, Some(crate::Leave::Cancelled));
}

#[test]
fn a_cancel_routes_only_to_an_active_member_and_leaves_its_whole_unit() {
    let (mut landing, _) = stacked(3);
    landing.members[0].unit = landing.members[1].unit;
    let cancelled = landing.members[1].change;
    let unrelated = landing.members[2].clone();
    assert_eq!(crate::leave(landing.clone(), u64::MAX), landing, "a foreign change has no member to cancel");
    let next = crate::leave(landing.clone(), cancelled);
    assert_eq!(next.members[0].left, Some(crate::Leave::Unit { change: cancelled }));
    assert_eq!(next.members[1].left, Some(crate::Leave::Cancelled));
    assert_eq!(next.members[2], unrelated);
    assert_eq!(next.members[1].candidate, landing.members[1].candidate);
    assert_eq!(crate::leave(next.clone(), cancelled), next, "a second cancel cannot mark a leave again");
}

#[test]
fn single_landing_cancellation_preserves_recorded_members() {
    let (mut landing, mut f) = stacked(2);
    landing.round = crate::Round::new(Box::new([]));
    landing.phase = Phase::Turn { at: at(4) };
    landing.members[0].landed = landing.members[0].candidate;
    let landed = landing.members[0].clone();
    assert_eq!(crate::leave(landing.clone(), landed.change), landing);
    let ordinary = decide(&landing, &f);
    f.members[0].cancelled = true;
    assert_eq!(decide(&landing, &f), ordinary, "cancellation is not a departure for a landed member");

    f.members[1].cancelled = true;
    let via_fact = decide(&landing, &f);
    let via_cancel = crate::leave(landing.clone(), landing.members[1].change);
    assert_eq!(via_fact.decision, Decision::None);
    assert_eq!(via_fact.landing, via_cancel);
    assert_eq!(via_cancel.members.as_ref(), &[landed]);
    assert_eq!(via_cancel.phase, Phase::Preparing, "the other member leaves, not the landed one");
}

#[test]
fn a_refused_merge_holds_without_discarding_its_candidate() {
    let mut f = facts();
    f.round_pull = crate::RoundPull::Open;
    f.merge_refused = true;
    f.members[0].merge = Status::Failed;
    let next = decide(&turn(), &f);
    assert_eq!(next.decision, Decision::Hold(Hold::Turn));
    assert_eq!(next.landing.members[0].candidate, Some(HEAD));
    assert_eq!(next.landing.stale_proofs, 0);
}

#[test]
fn an_unchanged_candidate_keeps_its_proofs_and_preparation() {
    let mut landing = keyed();
    landing.phase = Phase::Preparing;
    let next = decide(&landing, &facts());
    assert_eq!(next.landing.members, landing.members);
    assert_eq!(next.landing.preparation, landing.preparation);
    assert_eq!(next.landing.phase, Phase::Proving);
}
#[test]
fn the_same_snapshot_always_gives_the_same_decision() {
    for landing in [landing_of_one(), preparing(), keyed(), dispatched(), turn()] {
        assert_eq!(decide(&landing, &facts()), decide(&landing, &facts()));
    }
}

#[test]
fn a_single_landing_keeps_its_candidate_and_merges_without_a_round_pull() {
    let mut landing = turn();
    landing.round = crate::Round::new(Box::new([]));
    let f = facts();
    let next = decide(&landing, &f);
    assert_eq!(next.decision, Decision::Merge { member: 0, candidate: HEAD });
    assert!(next.landing.round.branch.is_empty());
    let mut readback = f;
    readback.members[0].merged = Some(HEAD);
    let next = decide(&next.landing, &readback);
    assert_eq!(next.decision, Decision::Finish);
    assert_eq!(next.landing.members[0].landed, Some(HEAD));
}

#[test]
fn a_single_landing_prepares_its_member_without_opening_a_round() {
    let mut landing = preparing();
    landing.round = crate::Round::new(Box::new([]));
    let mut f = facts();
    f.members[0].contains_main = Status::Failed;
    let next = decide(&landing, &f);
    assert_eq!(next.decision, Decision::Prepare { member: 0, head: HEAD, main: MAIN });
    assert!(next.landing.round.branch.is_empty());
    f.members[0].contains_main = Status::Passed;
    let next = decide(&next.landing, &f);
    assert_eq!(next.landing.phase, Phase::Proving);
    assert!(next.landing.round.pull.is_none());
}

pub(crate) fn stack(count: usize) -> Landing {
    let mut landing = preparing();
    let template = landing.members[0].clone();
    let mut members = skein_lib::List::with_capacity(u32::try_from(count).unwrap());
    for index in 0..count {
        let change = u64::try_from(index.checked_add(1).unwrap()).unwrap();
        members
            .push(Member {
                change,
                unit: u16::try_from(index).unwrap(),
                branch: skein_lib::bytes::concat(&[b"temper/1/l61-", skein_lib::Decimal::of(change).as_bytes()]),
                ..template.clone()
            })
            .unwrap();
    }
    landing.members = members.into_boxed();
    landing
}
pub(crate) fn stack_facts(count: usize) -> Facts {
    let mut f = facts();
    let template = f.members[0].clone();
    let mut members = skein_lib::List::with_capacity(u32::try_from(count).unwrap());
    for index in 0..count {
        members.push(MemberFacts { head: head(index), candidate: None, ..template.clone() }).unwrap();
    }
    f.members = members.into_boxed();
    f.opened = None;
    f.opening = Status::Unknown;
    f
}
pub(crate) fn head(index: usize) -> [u8; 32] {
    [u8::try_from(index.checked_add(10).unwrap()).unwrap(); 32]
}
pub(crate) fn prefix(index: usize) -> [u8; 32] {
    [u8::try_from(index.checked_add(20).unwrap()).unwrap(); 32]
}
fn found(f: &mut Facts) {
    for (index, fresh) in f.members.iter_mut().enumerate() {
        fresh.candidate = Some((prefix(index), crate::Combine::Merge));
    }
}
pub(crate) fn stacked(count: usize) -> (Landing, Facts) {
    let mut f = stack_facts(count);
    found(&mut f);
    f.opened = Some(99);
    f.opening = Status::Passed;
    let next = decide(&stack(count), &f);
    assert_eq!(next.landing.phase, Phase::Proving);
    (next.landing, f)
}

#[test]
fn a_candidate_fault_closes_the_round_and_only_the_survivor_restacks() {
    let (mut landing, mut f) = stacked(2);
    landing.phase = Phase::Turn { at: at(0) };
    for (member, fresh) in landing.members.iter_mut().zip(f.members.iter_mut()) {
        member.gates = Box::new([]);
        fresh.gates = Box::new([]);
        fresh.failed = Box::new([]);
    }
    let faulted = crate::candidate_fault(landing, &f, &[true, false], crate::Leave::Held);
    assert_eq!(faulted.decision, Decision::Leave { member: 0, why: crate::Leave::Held });
    assert_eq!(faulted.landing.round.ending, Some(crate::RoundEnd::Leave));
    assert_eq!(decide(&faulted.landing, &f).decision, Decision::Close);
    f.closed = Status::Passed;
    for member in &mut f.members {
        member.deleted = Status::Passed;
        member.candidate = None;
    }
    let cleaned = decide(&faulted.landing, &f);
    assert!(cleaned.landing.members[1].candidate.is_none());
    f.opened = None;
    let restacking = decide(&cleaned.landing, &f);
    assert_eq!(restacking.decision, Decision::Prepare { member: 1, head: head(1), main: MAIN });
    f.members[1].candidate = Some((NEW, crate::Combine::Merge));
    f.opened = Some(100);
    let proved = decide(&restacking.landing, &f);
    let proved = decide(&proved.landing, &f);
    assert_eq!(proved.decision, Decision::Proved);
    f.turn_free = true;
    f.round_pull = crate::RoundPull::Open;
    let entered = decide(&proved.landing, &f);
    let merge = decide(&entered.landing, &f);
    assert_eq!(merge.decision, Decision::Merge { member: 1, candidate: NEW });
    f.members[1].main = NEW;
    f.members[1].merged = Some(NEW);
    let made = decide(&merge.landing, &f);
    assert_eq!(made.decision, Decision::Landed { member: 1, prefix: NEW });
    assert_eq!(decide(&made.landing, &f).decision, Decision::Finish);
}

#[test]
fn a_stack_of_three_prepares_once_and_proves_only_its_top() {
    let mut f = stack_facts(3);
    let prepare = decide(&stack(3), &f);
    assert_eq!(prepare.decision, Decision::Prepare { member: 0, head: head(0), main: MAIN });
    assert_eq!(prepare.landing.preparation, 1);
    for member in &prepare.landing.members {
        assert_eq!(member.base, Some(MAIN));
    }
    f.preparation = crate::Preparation::Running;
    assert_eq!(decide(&prepare.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
    found(&mut f);
    assert_eq!(decide(&prepare.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
    f.preparation = crate::Preparation::Idle;
    let open = decide(&prepare.landing, &f);
    assert_eq!(open.decision, Decision::Open);
    assert_eq!(open.landing.preparation, 1);
    f.opened = Some(99);
    let proving = decide(&open.landing, &f);
    let key = decide(&proving.landing, &f);
    assert_eq!(key.decision, Decision::Key { member: 2, gate: 0, candidate: prefix(2) });
    f.members[2].gates[0].key = Some(KEY);
    let dispatch = decide(&key.landing, &f);
    assert_eq!(dispatch.decision, Decision::Dispatch { member: 2, gate: 0, key: KEY, try_: 1 });
    let post = decide(&dispatch.landing, &f);
    assert_eq!(post.decision, Decision::Post { member: 2, gate: 0, posting: Posting::Pending });
    f.members[2].gates[0].receipt = Status::Passed;
    let passed = decide(&post.landing, &f);
    assert_eq!(passed.decision, Decision::Post { member: 2, gate: 0, posting: Posting::Ran { passed: true } });
    assert_eq!(decide(&passed.landing, &f).decision, Decision::Proved);
    for member in &passed.landing.members[..2] {
        assert_eq!(member.gates[0].proof, Proof::Unkeyed);
    }
}

#[test]
fn prefixes_found_are_taken_and_a_failed_job_without_progress_holds() {
    let mut f = stack_facts(3);
    f.members[0].candidate = Some((prefix(0), crate::Combine::Merge));
    f.members[1].candidate = Some((prefix(1), crate::Combine::Squash));
    f.preparation = crate::Preparation::Failed;
    let taken = decide(&stack(3), &f);
    assert_eq!(taken.decision, Decision::Prepare { member: 2, head: head(2), main: prefix(1) });
    assert_eq!(taken.landing.members[1].combined, Some(crate::Combine::Squash));
    assert_eq!(decide(&taken.landing, &f).decision, Decision::Hold(Hold::Prepare));
    f.members[2].candidate = Some((prefix(2), crate::Combine::Merge));
    assert_eq!(decide(&taken.landing, &f).decision, Decision::Open);
    let empty = stack_facts(3);
    let asked = decide(&stack(3), &empty);
    let mut failed = empty;
    failed.preparation = crate::Preparation::Failed;
    assert_eq!(decide(&asked.landing, &failed).decision, Decision::Hold(Hold::Prepare));
}

#[test]
fn a_prepare_that_answered_with_a_conflict_leaves_the_member_it_asked_for() {
    let mut f = stack_facts(2);
    let asked = decide(&stack(2), &f);
    assert_eq!(asked.decision, Decision::Prepare { member: 0, head: head(0), main: MAIN });
    f.preparation = crate::Preparation::Conflict;
    let left = decide(&asked.landing, &f);
    assert_eq!(left.decision, Decision::Leave { member: 0, why: crate::Leave::Conflict });
    assert_eq!(left.landing.round.ending, None, "the other member goes on");
}

#[test]
fn conflicts_at_the_job_leave_without_ending_the_stack() {
    for (outcome, why) in [
        (crate::Outcome::Conflict, crate::Leave::Conflict),
        (crate::Outcome::EarlierConflict, crate::Leave::EarlierConflict),
    ] {
        let mut f = stack_facts(3);
        let asked = decide(&stack(3), &f);
        f.members[0].candidate = Some((prefix(0), crate::Combine::Merge));
        f.members[1].outcome = Some(outcome);
        f.members[2].candidate = Some((prefix(2), crate::Combine::Merge));
        let left = decide(&asked.landing, &f);
        assert_eq!(left.decision, Decision::Leave { member: 1, why });
        assert_eq!(left.landing.round.ending, None);
        let open = decide(&left.landing, &f);
        assert_eq!(open.decision, Decision::Open);
        f.opened = Some(99);
        let proving = decide(&open.landing, &f);
        f.members[2].gates[0].key = Some(KEY);
        f.members[2].gates[0].receipt = Status::Passed;
        let post = decide(&proving.landing, &f);
        assert_eq!(decide(&post.landing, &f).decision, Decision::Proved);
        assert_eq!(post.landing.members[0].candidate, Some(prefix(0)));
        assert_eq!(post.landing.members[1].candidate, None);
    }
}

#[test]
fn leaving_mid_proof_deletes_only_the_changed_suffix_then_restacks() {
    let (mut landing, mut f) = stacked(3);
    landing.members[0].gates[0] = GateProof { proof: Proof::Passed { key: KEY }, posted: Posted::Verdict, faults: 0 };
    f.members[1].head = NEW;
    let left = decide(&landing, &f);
    assert_eq!(left.decision, Decision::Leave { member: 1, why: crate::Leave::HeadMoved { head: NEW } });
    assert_eq!(left.landing.round.changed, Some(1));
    assert_eq!(decide(&left.landing, &f).decision, Decision::Close);
    f.closed = Status::Passed;
    let delete = decide(&left.landing, &f);
    assert_eq!(delete.decision, Decision::Delete { member: 1 });
    f.members[1].deleted = Status::Passed;
    let delete = decide(&delete.landing, &f);
    assert_eq!(delete.decision, Decision::Delete { member: 2 });
    f.members[2].deleted = Status::Passed;
    let clean = decide(&delete.landing, &f);
    assert_eq!(clean.landing.members[0], landing.members[0]);
    for member in &clean.landing.members[1..] {
        assert!(member.candidate.is_none());
    }
    f.members[1].candidate = None;
    f.members[2].candidate = None;
    f.opened = None;
    let prepare = decide(&clean.landing, &f);
    assert_eq!(prepare.decision, Decision::Prepare { member: 2, head: head(2), main: prefix(0) });
    f.members[2].candidate = Some(([40; 32], crate::Combine::Merge));
    f.opened = Some(100);
    let proving = decide(&prepare.landing, &f);
    f.members[2].gates[0].key = Some(KEY);
    f.members[2].gates[0].receipt = Status::Passed;
    let receipt = decide(&proving.landing, &f);
    assert_eq!(receipt.decision, Decision::Post { member: 2, gate: 0, posting: Posting::Received });
    assert_eq!(decide(&receipt.landing, &f).decision, Decision::Proved);
}

#[test]
fn a_top_that_leaves_opens_the_kept_prefix_without_a_job() {
    let (landing, mut f) = stacked(3);
    f.members[2].head = NEW;
    let left = decide(&landing, &f);
    f.closed = Status::Passed;
    let delete = decide(&left.landing, &f);
    assert_eq!(delete.decision, Decision::Delete { member: 2 });
    f.members[2].deleted = Status::Passed;
    let clean = decide(&delete.landing, &f);
    assert_eq!(clean.landing.preparation, 2);
    f.opened = None;
    assert_eq!(decide(&clean.landing, &f).decision, Decision::Open);
    f.opened = Some(100);
    let proving = decide(&clean.landing, &f);
    assert_eq!(decide(&proving.landing, &f).decision, Decision::Key { member: 1, gate: 0, candidate: prefix(1) });
}

#[test]
fn leaving_cascades_over_units_and_dependencies_before_notifications() {
    let (mut landing, mut f) = stacked(4);
    landing.members[0].unit = 1;
    landing.members[1].unit = 1;
    f.members[2].dependencies = Box::new([1]);
    f.members[3].dependencies = Box::new([2]);
    f.members[1].cancelled = true;
    let left = decide(&landing, &f);
    assert_eq!(left.decision, Decision::Leave { member: 0, why: crate::Leave::Unit { change: 2 } });
    assert_eq!(left.landing.round.changed, Some(0));
    assert_eq!(left.landing.members[1].left, Some(crate::Leave::Cancelled));
    assert_eq!(left.landing.members[2].left, Some(crate::Leave::Dependency { change: 2 }));
    assert_eq!(left.landing.members[3].left, Some(crate::Leave::Dependency { change: 3 }));
    let mut landing = left.landing;
    for member in 1..4 {
        let next = decide(&landing, &f);
        assert_eq!(next.decision, Decision::Leave { member, why: landing.members[usize::from(member)].left.unwrap() });
        landing = next.landing;
    }
    assert_eq!(decide(&landing, &f).decision, Decision::Close);
}

#[test]
fn a_red_round_of_one_unit_repairs_every_member() {
    let (mut landing, mut f) = stacked(3);
    for member in &mut landing.members {
        member.unit = 0;
    }
    f.members[2].gates[0].key = Some(KEY);
    f.members[2].gates[0].receipt = Status::Failed;
    f.members[2].gates[0].run = 71;
    for member in 0..3 {
        let next = decide(&landing, &f);
        assert_eq!(next.decision, Decision::Leave { member, why: crate::Leave::Failed { gate: 0, run: 71 } });
        landing = next.landing;
    }
}

pub(crate) fn search_receipts(receipts: &[Status]) -> (Landing, Facts, Box<[u16]>) {
    let (mut landing, mut f) = stacked(receipts.len());
    for (index, fresh) in f.members.iter_mut().enumerate() {
        fresh.gates[0].key = Some([u8::try_from(index).unwrap(); 32]);
        fresh.gates[0].receipt = receipts[index];
        fresh.gates[0].run = 71_u64.checked_add(u64::try_from(index).unwrap()).unwrap();
    }
    let mut probes = skein_lib::List::with_capacity(3);
    for _ in 0_u32..40 {
        let next = decide(&landing, &f);
        if next.landing.round.search != landing.round.search
            && let Some(probe) = crate::probe(&next.landing)
        {
            probes.push(probe.checked_add(1).unwrap()).unwrap();
        }
        landing = next.landing;
        if landing.round.ending == Some(crate::RoundEnd::Cut) {
            return (landing, f, probes.into_boxed());
        }
    }
    panic!("search did not hold its boundary: {landing:?}");
}

#[test]
fn red_rounds_probe_midpoint_unit_boundaries_and_hold_the_breaking_unit() {
    for n in 2_usize..=5 {
        for k in 1..=n {
            let mut receipts = skein_lib::List::with_capacity(5);
            for prefix in 1..=n {
                receipts.push(if prefix < k { Status::Passed } else { Status::Failed }).unwrap();
            }
            let (landing, _, probes) = search_receipts(receipts.as_slice());
            let mut expected = skein_lib::List::with_capacity(3);
            let (mut green, mut red) = (0, n);
            while red.checked_sub(green).unwrap() > 1 {
                let midpoint = green.checked_add(red.checked_sub(green).unwrap().checked_div(2).unwrap()).unwrap();
                expected.push(u16::try_from(midpoint).unwrap()).unwrap();
                if midpoint < k {
                    green = midpoint;
                } else {
                    red = midpoint;
                }
            }
            assert_eq!(probes.as_ref(), expected.as_slice(), "n {n}, k {k}");
            assert_eq!(
                landing.round.search,
                Some(crate::Search {
                    tests: crate::SearchTests::Whole,
                    green: u16::try_from(k.checked_sub(1).unwrap()).unwrap(),
                    red: u16::try_from(k).unwrap()
                })
            );
            assert!(
                probes.len()
                    <= usize::try_from(usize::BITS.checked_sub((n.checked_sub(1).unwrap()).leading_zeros()).unwrap())
                        .unwrap()
            );
            for (index, member) in landing.members.iter().enumerate() {
                assert_eq!(
                    member.left,
                    if index.checked_add(1).unwrap() == k {
                        Some(crate::Leave::Blamed {
                            gate: 0,
                            run: 71_u64.checked_add(u64::try_from(index).unwrap()).unwrap(),
                            red: prefix(index),
                            green: if k == 1 { MAIN } else { prefix(index.checked_sub(1).unwrap()) },
                        })
                    } else {
                        None
                    }
                );
            }
        }
    }
}

#[test]
fn the_search_holds_an_observed_boundary_not_the_lowest_red() {
    let (landing, _, probes) = search_receipts(&[Status::Failed, Status::Passed, Status::Passed, Status::Failed]);
    assert_eq!(probes.as_ref(), [2, 3]);
    assert_eq!(landing.round.search, Some(crate::Search { tests: crate::SearchTests::Whole, green: 3, red: 4 }));
    for member in &landing.members[..3] {
        assert!(member.left.is_none());
    }
}

#[test]
fn judgement_is_asked_once_per_member_and_all_must_hold() {
    let (mut landing, mut f) = stacked(3);
    for fresh in &mut f.members {
        fresh.judgement = Status::Pending;
    }
    for member in 0..3 {
        let next = decide(&landing, &f);
        assert_eq!(next.decision, Decision::Judge { member });
        assert_eq!(next.landing.members[usize::from(member)].candidate, Some(prefix(usize::from(member))));
        landing = next.landing;
    }
    f.members[2].gates[0].key = Some(KEY);
    f.members[2].gates[0].receipt = Status::Passed;
    let post = decide(&landing, &f);
    assert_eq!(
        decide(&post.landing, &f).decision,
        Decision::Wait { until: None, on: Awaited::Judgement { member: 0 } }
    );
    for fresh in &mut f.members {
        fresh.judgement = Status::Passed;
    }
    assert_eq!(decide(&post.landing, &f).decision, Decision::Proved);
    f.members[1].refused = Some(75);
    assert_eq!(
        decide(&post.landing, &f).decision,
        Decision::Leave { member: 1, why: crate::Leave::Refused { gate: 75 } }
    );
}

#[test]
fn a_way_review_added_at_the_turn_is_judged_before_the_stack_merges() {
    let (mut row, mut facts) = stacked(2);
    row.phase = Phase::Turn { at: at(4) };
    facts.members[0].judge_at_turn = true;
    facts.members[0].judgement = Status::Pending;
    let asked = decide(&row, &facts);
    assert_eq!(asked.decision, Decision::Judge { member: 0 });
    let waiting = decide(&asked.landing, &facts);
    assert_eq!(waiting.decision, Decision::Wait { until: None, on: Awaited::Judgement { member: 0 } });
    facts.members[0].judgement = Status::Passed;
    assert_eq!(decide(&waiting.landing, &facts).decision, Decision::Merge { member: 1, candidate: prefix(1) });
}

#[test]
fn a_merged_member_waits_for_detection_before_its_change_can_close() {
    let (mut landing, mut f) = stacked(1);
    landing.phase = Phase::Turn { at: at(4) };
    f.members[0].main = prefix(0);
    let waiting = decide(&landing, &f);
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
    assert_eq!(waiting.landing.members[0].landed, Some(prefix(0)));
    assert!(!waiting.landing.members[0].told);
    f.members[0].merged = Some(prefix(0));
    let landed = decide(&waiting.landing, &f);
    assert_eq!(landed.decision, Decision::Landed { member: 0, prefix: prefix(0) });
    assert!(landed.landing.members[0].told);
    assert_eq!(decide(&landed.landing, &f).decision, Decision::Finish);
}

#[test]
fn the_turn_rebuilds_stale_stacks_and_lands_each_member_at_its_prefix() {
    let (mut landing, mut f) = stacked(3);
    landing.phase = Phase::Turn { at: at(4) };
    landing.members[0].combined = Some(crate::Combine::Squash);
    landing.members[2].combined = Some(crate::Combine::Squash);
    assert_eq!(decide(&landing, &f).decision, Decision::Merge { member: 2, candidate: prefix(2) });
    f.members[2].merge = Status::Passed;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
    for fresh in &mut f.members {
        fresh.main = prefix(2);
    }
    let record = decide(&landing, &f);
    assert_eq!(record.decision, Decision::Record { member: 0, prefix: prefix(0) });
    for (i, member) in record.landing.members.iter().enumerate() {
        assert_eq!(member.landed, Some(prefix(i)));
    }
    f.members[0].record = Status::Passed;
    f.members[1].merged = Some(prefix(1));
    let told = decide(&record.landing, &f);
    assert_eq!(told.decision, Decision::Landed { member: 0, prefix: prefix(0) });
    let told = decide(&told.landing, &f);
    assert_eq!(told.decision, Decision::Landed { member: 1, prefix: prefix(1) });
    let record = decide(&told.landing, &f);
    assert_eq!(record.decision, Decision::Record { member: 2, prefix: prefix(2) });
    f.members[2].record = Status::Passed;
    let told = decide(&record.landing, &f);
    assert_eq!(told.decision, Decision::Landed { member: 2, prefix: prefix(2) });
    assert_eq!(decide(&told.landing, &f).decision, Decision::Finish);

    let (mut landing, mut f) = stacked(3);
    landing.phase = Phase::Turn { at: at(4) };
    for fresh in &mut f.members {
        fresh.main = NEW;
    }
    let stale = decide(&landing, &f);
    assert_eq!(stale.landing.round.ending, Some(crate::RoundEnd::Stale));
    f.closed = Status::Passed;
    for member in 0..3 {
        assert_eq!(decide(&stale.landing, &f).decision, Decision::Delete { member });
        f.members[usize::from(member)].deleted = Status::Passed;
    }
    let clean = decide(&stale.landing, &f);
    assert_eq!(clean.decision, Decision::Stale);
    for fresh in &mut f.members {
        fresh.candidate = None;
    }
    let rebuild = decide(&clean.landing, &f);
    assert_eq!(rebuild.decision, Decision::Prepare { member: 0, head: head(0), main: NEW });
    for member in &rebuild.landing.members {
        assert_eq!(member.base, Some(NEW));
        assert!(member.candidate.is_none());
    }
}

#[test]
fn a_member_the_base_contains_is_told_and_the_stack_goes_on() {
    let mut f = stack_facts(3);
    f.members[0].contained = Status::Passed;
    let landed = decide(&stack(3), &f);
    assert_eq!(landed.decision, Decision::Landed { member: 0, prefix: MAIN });
    assert_eq!(landed.landing.phase, Phase::Preparing);
    assert_eq!(decide(&landed.landing, &f).decision, Decision::Prepare { member: 1, head: head(1), main: MAIN });
}

#[test]
fn probes_dispatch_only_blocking_gates_wait_by_key_and_bound_runner_faults() {
    let (mut landing, mut f) = stacked(4);
    landing.round.search = Some(crate::Search { tests: crate::SearchTests::Whole, green: 0, red: 4 });
    let proof = landing.members[1].gates[0];
    let fact = f.members[1].gates[0];
    landing.members[1].gates = Box::new([proof, proof]);
    f.members[1].gates = Box::new([GateFacts { blocking: false, ..fact }, fact]);
    assert_eq!(decide(&landing, &f).decision, Decision::Key { member: 1, gate: 1, candidate: prefix(1) });
    f.members[1].gates[1].key = Some(KEY);
    f.members[1].gates[1].flight = Flight::Other;
    let waiting = decide(&landing, &f);
    assert!(matches_wait(waiting.decision));
    assert_eq!(waiting.landing.round.search, landing.round.search);
    f.members[1].gates[1].flight = Flight::None;
    let dispatched = decide(&waiting.landing, &f);
    assert_eq!(dispatched.decision, Decision::Dispatch { member: 1, gate: 1, key: KEY, try_: 1 });
    let posted = decide(&dispatched.landing, &f);
    assert_eq!(posted.decision, Decision::Post { member: 1, gate: 1, posting: Posting::Pending });
    let mut in_flight = posted.landing;
    f.members[1].gates[1].flight = Flight::Mine { run: Some(Verdict::Running) };
    assert!(matches_wait(decide(&in_flight, &f).decision));
    for attempt in 2..=3 {
        f.members[1].gates[1].flight = Flight::Mine { run: Some(Verdict::Fault(Fault::SetUp)) };
        let retry = decide(&in_flight, &f);
        assert_eq!(retry.decision, Decision::Retry { member: 1, gate: 1, key: KEY, try_: attempt });
        in_flight = retry.landing;
    }
    assert_eq!(decide(&in_flight, &f).decision, Decision::Hold(Hold::Faults { member: 1, gate: 1 }));
    f.members[1].gates[1].flight = Flight::Mine { run: Some(Verdict::Running) };
    f.members[1].gates[1].expired = Some(88);
    assert_eq!(decide(&in_flight, &f).decision, Decision::Hold(Hold::Timeout { member: 1, gate: 1, run: 88 }));
    f.members[1].gates[1].expired = None;
    f.members[1].gates[1].receipt = Status::Passed;
    let post = decide(&in_flight, &f);
    let green = decide(&post.landing, &f);
    assert_eq!(green.landing.round.search, Some(crate::Search { tests: crate::SearchTests::Whole, green: 2, red: 4 }));
    f.members[1].gates[1].receipt = Status::Failed;
    f.members[3].gates[0].expired = Some(99);
    let next_probe = decide(&green.landing, &f);
    assert_eq!(next_probe.decision, Decision::Key { member: 2, gate: 0, candidate: prefix(2) });
    assert_eq!(next_probe.landing.round.search, green.landing.round.search);
    f.members[1].gates[1].receipt = Status::Passed;
    f.members[2].gates[0].key = Some([8; 32]);
    f.members[2].gates[0].receipt = Status::Failed;
    let mut boundary = next_probe.landing;
    for _ in 0_u32..10 {
        boundary = decide(&boundary, &f).landing;
        if boundary.round.ending == Some(crate::RoundEnd::Cut) {
            break;
        }
    }
    assert_eq!(boundary.round.search, Some(crate::Search { tests: crate::SearchTests::Whole, green: 2, red: 3 }));
    f.closed = Status::Passed;
    f.members[2].deleted = Status::Passed;
    f.members[3].deleted = Status::Passed;
    let cut = decide(&boundary, &f);
    assert!(cut.landing.members[2].candidate.is_none());
    let opened = decide(&cut.landing, &f);
    assert_eq!(decide(&opened.landing, &f).decision, Decision::Proved);
}
#[expect(clippy::match_like_matches_macro, reason = "policy cases use no matches macro")]
fn matches_wait(decision: Decision) -> bool {
    if let Decision::Wait { .. } = decision { true } else { false }
}

#[test]
fn the_green_turn_opens_after_the_cut_and_stale_or_moved_green_ends_unlanded() {
    for moved in [false, true] {
        let (mut landing, mut f, _) = search_receipts(&[Status::Passed, Status::Failed, Status::Failed]);
        assert_eq!(decide(&landing, &f).decision, Decision::Close);
        f.closed = Status::Passed;
        for member in 1..=2 {
            let deleted = decide(&landing, &f);
            assert_eq!(deleted.decision, Decision::Delete { member });
            f.members[usize::from(member)].deleted = Status::Passed;
            landing = deleted.landing;
        }
        landing = decide(&landing, &f).landing;
        assert!(landing.members[2].candidate.is_none());
        assert_eq!(landing.preparation, 1);
        f.opened = None;
        f.opening = Status::Unknown;
        assert_eq!(decide(&landing, &f).decision, Decision::Open);
        f.opened = Some(100);
        landing = decide(&landing, &f).landing;
        let proved = decide(&landing, &f);
        assert_eq!(proved.decision, Decision::Proved);
        landing = proved.landing;
        f.turn_free = true;
        landing = decide(&landing, &f).landing;
        assert_eq!(decide(&landing, &f).decision, Decision::Merge { member: 0, candidate: prefix(0) });
        if moved {
            f.members[0].head = NEW;
        } else {
            for fresh in &mut f.members {
                fresh.main = NEW;
            }
        }
        let ended = decide(&landing, &f);
        assert_eq!(
            ended.landing.round.ending,
            Some(if moved { crate::RoundEnd::Leave } else { crate::RoundEnd::Stale })
        );
        assert!(ended.landing.members[0].landed.is_none());
        assert!(ended.landing.members[2].left.is_none());
    }
}

#[test]
fn a_new_round_blames_its_own_boundary_not_a_previous_rounds_unit() {
    let (mut landing, mut f) = stacked(4);
    landing.preparation = 2;
    landing.members[0].left = Some(crate::Leave::Blamed { gate: 0, run: 1, red: prefix(0), green: MAIN });
    landing.members[0].leave_told = true;
    landing.members[0].candidate = None;
    landing.members[0].base = None;
    landing.round.search = Some(crate::Search { tests: crate::SearchTests::Whole, green: 0, red: 4 });
    for (index, fresh) in f.members.iter_mut().enumerate() {
        fresh.gates[0].key = Some([u8::try_from(index).unwrap(); 32]);
        fresh.gates[0].receipt = if index == 1 { Status::Passed } else { Status::Failed };
        fresh.gates[0].run = 71;
    }
    for _ in 0_u32..20 {
        landing = decide(&landing, &f).landing;
        if landing.round.ending.is_some() {
            break;
        }
    }
    assert_eq!(landing.round.search, Some(crate::Search { tests: crate::SearchTests::Whole, green: 2, red: 3 }));
    assert_eq!(
        landing.members[2].left,
        Some(crate::Leave::Blamed { gate: 0, run: 71, red: prefix(2), green: prefix(1) })
    );
    assert!(landing.members[1].left.is_none());
    assert!(landing.members[3].left.is_none());
}

#[test]
fn a_merged_member_waits_for_its_pull_before_its_change_is_told() {
    let (mut landing, mut f) = stacked(3);
    landing.phase = Phase::Turn { at: at(10) };
    for fresh in &mut f.members {
        fresh.main = prefix(2);
    }
    let waiting = decide(&landing, &f);
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
    assert_eq!(waiting.landing.members[0].landed, Some(prefix(0)));
    assert!(!waiting.landing.members[0].told);
    f.members[0].merged = Some(prefix(0));
    let told = decide(&waiting.landing, &f);
    assert_eq!(told.decision, Decision::Landed { member: 0, prefix: prefix(0) });
    assert_eq!(decide(&told.landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
}

#[test]
fn a_forges_missing_merge_mark_cannot_keep_the_turn_past_its_poll() {
    let (mut landing, mut f) = stacked(3);
    landing.phase = Phase::Turn { at: at(10) };
    for fresh in &mut f.members {
        fresh.main = prefix(2);
    }
    let waiting = decide(&landing, &f);
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
    let told = step(&waiting.landing, &f, &PROJECT, &LIMITS, at(15));
    assert_eq!(told.decision, Decision::Landed { member: 0, prefix: prefix(0) });
    let restored = told.landing.clone();
    let told = step(&restored, &f, &PROJECT, &LIMITS, at(16));
    assert_eq!(told.decision, Decision::Landed { member: 1, prefix: prefix(1) });
    let told = step(&told.landing, &f, &PROJECT, &LIMITS, at(16));
    assert_eq!(told.decision, Decision::Landed { member: 2, prefix: prefix(2) });
    let finished = step(&told.landing, &f, &PROJECT, &LIMITS, at(16));
    assert_eq!(finished.decision, Decision::Finish);
    assert_eq!(finished.landing.phase, Phase::Landed);
}

#[test]
fn a_late_merge_readback_gives_manual_detection_a_whole_poll() {
    let (mut landing, mut f) = stacked(3);
    landing.phase = Phase::Turn { at: at(10) };
    for fresh in &mut f.members {
        fresh.main = prefix(2);
    }
    let waiting = step(&landing, &f, &PROJECT, &LIMITS, at(100));
    assert_eq!(waiting.decision, Decision::Wait { until: Some(at(105)), on: Awaited::Merge });
    assert_eq!(waiting.landing.members[0].landed, Some(prefix(0)));
    let restored = waiting.landing.clone();
    assert_eq!(
        step(&restored, &f, &PROJECT, &LIMITS, at(104)).decision,
        Decision::Wait { until: Some(at(105)), on: Awaited::Merge }
    );
    assert_eq!(
        step(&restored, &f, &PROJECT, &LIMITS, at(105)).decision,
        Decision::Landed { member: 0, prefix: prefix(0) }
    );
}

#[test]
fn a_prepare_intent_waits_only_once_its_job_is_admitted() {
    let mut f = stack_facts(3);
    f.preparation = crate::Preparation::Absent;
    let asked = decide(&stack(3), &f);
    // A second absence asks again once its poll has passed.
    let reoffered = step(&decide(&asked.landing, &f).landing, &f, &PROJECT, &LIMITS, at(15));
    assert_eq!(reoffered.decision, asked.decision);
    assert_eq!(reoffered.landing.preparation, asked.landing.preparation);
    f.preparation = crate::Preparation::Running;
    assert_eq!(decide(&reoffered.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
    f.preparation = crate::Preparation::Idle;
    assert_eq!(decide(&reoffered.landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Prefixes });
    found(&mut f);
    assert_eq!(decide(&reoffered.landing, &f).decision, Decision::Open);
}

#[test]
fn the_same_absent_prepare_is_asked_again_once_after_a_poll_then_held() {
    let mut f = stack_facts(3);
    f.preparation = crate::Preparation::Absent;
    let prepare = Decision::Prepare { member: 0, head: head(0), main: MAIN };
    let asked = decide(&stack(3), &f);
    assert_eq!(asked.decision, prepare);
    let backoff = decide(&asked.landing, &f);
    let poll = Decision::Wait { until: Some(at(15)), on: Awaited::Prefixes };
    assert_eq!(backoff.decision, poll);
    assert_eq!(step(&backoff.landing, &f, &PROJECT, &LIMITS, at(14)).decision, poll);
    let again = step(&backoff.landing, &f, &PROJECT, &LIMITS, at(15));
    assert_eq!(again.decision, prepare);
    let held = step(&again.landing, &f, &PROJECT, &LIMITS, at(40));
    assert_eq!(held.decision, Decision::Hold(Hold::Prepare));
    assert_eq!(held.landing.phase, Phase::Held { was: Box::new(Phase::Preparing), why: Hold::Prepare });
    // A person's release asks again at once, in a new round.
    f.released = true;
    let released = decide(&held.landing, &f);
    f.released = false;
    let stale = decide(&released.landing, &f);
    assert_eq!(stale.decision, Decision::Stale);
    assert_eq!(decide(&stale.landing, &f).decision, prepare);
    // A head move, or a new main in a stale round, is another prepare, asked at once.
    let mut moved = f.clone();
    moved.members[0].head = NEW;
    let left = decide(&backoff.landing, &moved);
    assert_eq!(left.decision, Decision::Leave { member: 0, why: crate::Leave::HeadMoved { head: NEW } });
    assert_eq!(decide(&left.landing, &moved).decision, Decision::Prepare { member: 1, head: head(1), main: MAIN });
    let mut fresh = f.clone();
    found(&mut fresh);
    for member in &mut fresh.members {
        member.main = NEW;
        member.deleted = Status::Passed;
    }
    let ending = decide(&backoff.landing, &fresh);
    assert_eq!(ending.landing.round.ending, Some(crate::RoundEnd::Stale));
    let stale = decide(&ending.landing, &fresh);
    assert_eq!(stale.decision, Decision::Stale);
    for member in &mut fresh.members {
        member.candidate = None;
    }
    assert_eq!(decide(&stale.landing, &fresh).decision, Decision::Prepare { member: 0, head: head(0), main: NEW });
}

#[test]
fn a_released_prepares_prefix_is_deleted_before_the_stale_round_restarts() {
    let mut f = facts();
    f.members[0].candidate = None;
    let asked = decide(&preparing(), &f);
    let mut held = asked.landing;
    held.phase = Phase::Held { was: Box::new(Phase::Preparing), why: Hold::Prepare };
    f.released = true;
    f.members[0].main = NEW;
    f.members[0].candidate = Some((HEAD, crate::Combine::Merge));
    let released = decide(&held, &f);
    assert_eq!(released.landing.round.ending, Some(crate::RoundEnd::Stale));
    f.released = false;
    let cleanup = decide(&released.landing, &f);
    assert_eq!(cleanup.decision, Decision::Delete { member: 0 });
    assert_eq!(cleanup.landing.members[0].candidate, Some(HEAD));
    f.members[0].deleted = Status::Passed;
    let stale = decide(&cleanup.landing, &f);
    assert_eq!(stale.decision, Decision::Stale);
    f.members[0].candidate = None;
    let fresh = decide(&stale.landing, &f);
    assert_eq!(fresh.decision, Decision::Prepare { member: 0, head: HEAD, main: NEW });
    assert_eq!(fresh.landing.preparation, 2);
    assert_eq!(decide(&fresh.landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Prefixes });
}

#[test]
fn a_prepare_finishing_on_a_stale_base_closes_before_proof() {
    let mut f = facts();
    f.members[0].candidate = None;
    let asked = decide(&preparing(), &f);
    f.members[0].candidate = Some((HEAD, crate::Combine::Merge));
    f.members[0].main = NEW;
    let finished = decide(&asked.landing, &f);
    assert_eq!(finished.landing.phase, Phase::Preparing);
    assert_eq!(finished.landing.round.ending, Some(crate::RoundEnd::Stale));
    assert_eq!(finished.landing.preparation, 1);
    assert_eq!(finished.landing.members[0].candidate, Some(HEAD));
    assert_eq!(finished.decision, Decision::None);
    f.preparation = crate::Preparation::Running;
    assert_eq!(decide(&finished.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
}

#[test]
fn cleanup_does_not_restore_a_departed_members_unrecorded_prefix() {
    let (mut landing, mut f) = stacked(3);
    landing.members[1].candidate = None;
    landing.members[1].combined = None;
    landing.members[1].left = Some(crate::Leave::Cancelled);
    landing.members[1].leave_told = true;
    landing.round.ending = Some(crate::RoundEnd::Leave);
    landing.round.changed = Some(2);
    f.closed = Status::Passed;
    f.members[2].deleted = Status::Passed;
    let closed = decide(&landing, &f);
    assert!(closed.landing.round.ending.is_none());
    assert_eq!(closed.landing.members[1].candidate, None);
    assert_eq!(closed.landing.members[1].combined, None);
}

#[test]
fn opening_and_cleanup_wait_on_the_first_outstanding_effect() {
    let mut f = stack_facts(2);
    found(&mut f);
    f.opening = Status::Pending;
    let opening = decide(&stack(2), &f);
    assert_eq!(opening.decision, Decision::Wait { until: None, on: Awaited::Open });
    f.opened = Some(99);
    let mut landing = decide(&opening.landing, &f).landing;
    landing.round.ending = Some(crate::RoundEnd::Stale);
    landing.round.changed = Some(0);
    f.preparation = crate::Preparation::Running;
    f.closed = Status::Pending;
    f.members[0].deleted = Status::Pending;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Prepare });
    f.preparation = crate::Preparation::Idle;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Close });
    f.closed = Status::Passed;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Delete { member: 0 } });
    f.members[0].deleted = Status::Passed;
    f.members[1].deleted = Status::Pending;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Delete { member: 1 } });
}

#[test]
fn a_failed_cleanup_fact_holds_the_landing() {
    const CASES: &[(Status, Status)] = &[(Status::Failed, Status::Unknown), (Status::Passed, Status::Failed)];
    let (mut landing, mut facts) = stacked(1);
    landing.round.ending = Some(crate::RoundEnd::Stale);
    for &(closed, deleted) in CASES {
        facts.closed = closed;
        facts.members[0].deleted = deleted;
        let stopped = decide(&landing, &facts);
        assert_eq!(stopped.decision, Decision::Hold(Hold::Cleanup));
        assert_eq!(stopped.landing.phase, Phase::Held { was: Box::new(Phase::Proving), why: Hold::Cleanup });
    }
}

#[test]
fn a_cleanup_release_reaches_the_next_rounds_prepare() {
    let (mut landing, mut facts) = stacked(1);
    landing.round.ending = Some(crate::RoundEnd::Stale);
    landing.round.cleanup = Some(b"delete branch refused".as_slice().into());
    landing.phase = Phase::Held { was: Box::new(Phase::Proving), why: Hold::Cleanup };
    facts.released = true;
    let resumed = decide(&landing, &facts);
    assert_eq!(resumed.decision, Decision::None);
    assert_eq!(resumed.landing.phase, Phase::Preparing);
    assert_eq!(resumed.landing.round.cleanup, None);
    facts.released = false;
    facts.closed = Status::Passed;
    facts.members[0].deleted = Status::Passed;
    let cleaned = decide(&resumed.landing, &facts);
    assert_eq!(cleaned.decision, Decision::Stale);
    facts.preparation = crate::Preparation::Absent;
    facts.members[0].candidate = None;
    facts.opened = None;
    facts.opening = Status::Unknown;
    let prepared = decide(&cleaned.landing, &facts);
    assert_eq!(prepared.decision, Decision::Prepare { member: 0, head: head(0), main: MAIN });
    assert_eq!(prepared.landing.preparation, 2, "the round after the one that held");
}

#[test]
fn a_squashed_member_waits_on_its_record() {
    let (mut landing, mut f) = stacked(2);
    landing.phase = Phase::Turn { at: at(10) };
    landing.members[0].combined = Some(crate::Combine::Squash);
    for fresh in &mut f.members {
        fresh.main = prefix(1);
    }
    f.members[0].record = Status::Pending;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Record { member: 0 } });
}

#[test]
fn the_first_judgement_wait_precedes_a_later_gate_wait() {
    let (mut landing, mut f) = stacked(2);
    landing.members[1].judging = true;
    f.members[1].judgement = Status::Pending;
    f.members[1].gates[0].key = Some(KEY);
    f.members[1].gates[0].flight = Flight::Other;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Judgement { member: 1 } });
    f.members[1].judgement = Status::Passed;
    assert_eq!(
        decide(&landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Receipt { member: 1, gate: 0 } }
    );
}

#[test]
fn a_single_member_polls_ancestry_unless_its_change_is_taking_the_ask() {
    let mut landing = preparing();
    landing.round = crate::Round::new(Box::new([]));
    let mut f = facts();
    f.members[0].contains_main = Status::Unknown;
    assert_eq!(
        decide(&landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Ancestry { member: 0 } }
    );
    f.members[0].contains_main = Status::Failed;
    let asked = decide(&landing, &f);
    assert_eq!(asked.decision, Decision::Prepare { member: 0, head: HEAD, main: MAIN });
    assert_eq!(
        decide(&asked.landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Ancestry { member: 0 } }
    );
    f.members[0].asked = true;
    assert_eq!(decide(&asked.landing, &f).decision, Decision::Wait { until: None, on: Awaited::Ready { member: 0 } });
}

#[test]
fn a_single_landing_names_its_run_receipt_post_and_merge_waits() {
    let mut landing = dispatched();
    landing.round = crate::Round::new(Box::new([]));
    let mut f = facts();
    f.members[0].gates[0].flight = Flight::Mine { run: Some(Verdict::Running) };
    assert_eq!(
        decide(&landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Run { member: 0, gate: 0 } }
    );
    f.members[0].gates[0].flight = Flight::Other;
    assert_eq!(
        decide(&landing, &f).decision,
        Decision::Wait { until: Some(at(15)), on: Awaited::Receipt { member: 0, gate: 0 } }
    );
    f.members[0].gates[0].receipt = Status::Passed;
    f.members[0].gates[0].posting = Status::Pending;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Post { member: 0, gate: 0 } });
    landing.phase = Phase::Turn { at: at(10) };
    f.members[0].merge = Status::Pending;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: None, on: Awaited::Merge });
    f.members[0].merge = Status::Passed;
    assert_eq!(decide(&landing, &f).decision, Decision::Wait { until: Some(at(15)), on: Awaited::Merge });
}

#[test]
fn a_failed_merge_is_settled_by_its_tip_and_fresh_round_pull() {
    use crate::{RoundEnd, RoundPull};
    // Each row changes a rule, rather than repeating the policy's state list.
    for (name, main, contains, pull, decision, landed, ending) in [
        (
            "tip holds candidate",
            [9; 32],
            Status::Passed,
            RoundPull::Closed,
            Decision::Landed { member: 0, prefix: HEAD },
            Some(HEAD),
            None,
        ),
        (
            "pull merged at candidate",
            MAIN,
            Status::Failed,
            RoundPull::Merged(HEAD),
            Decision::Landed { member: 0, prefix: HEAD },
            Some(HEAD),
            None,
        ),
        (
            "tip elsewhere",
            [9; 32],
            Status::Failed,
            RoundPull::Merged(HEAD),
            Decision::None,
            None,
            Some(RoundEnd::Stale),
        ),
        ("closed unmerged", MAIN, Status::Failed, RoundPull::Closed, Decision::None, None, Some(RoundEnd::Stale)),
        ("open at base", MAIN, Status::Failed, RoundPull::Open, Decision::Hold(Hold::Turn), None, None),
        (
            "merged elsewhere at base",
            MAIN,
            Status::Failed,
            RoundPull::Merged([9; 32]),
            Decision::Hold(Hold::Turn),
            None,
            None,
        ),
        (
            "unread",
            MAIN,
            Status::Failed,
            RoundPull::Unread,
            Decision::Wait { until: None, on: Awaited::Merge },
            None,
            None,
        ),
    ] {
        let mut f = facts();
        f.round_pull = pull;
        f.merge_refused = true;
        f.members[0].main = main;
        f.members[0].contains_candidate = contains;
        f.members[0].merge = Status::Failed;
        f.members[0].merged = Some(HEAD);
        let next = decide(&turn(), &f);
        assert_eq!(next.decision, decision, "{name}");
        assert_eq!(next.landing.members[0].landed, landed, "{name}");
        assert_eq!(next.landing.round.ending, ending, "{name}");
        if pull == RoundPull::Closed && main == MAIN {
            assert_eq!(next.landing.phase, Phase::Preparing, "a closed pull restacks as a release does");
        }
        let held = match next.landing.phase {
            Phase::Held { .. } => true,
            Phase::Waiting
            | Phase::Preparing
            | Phase::Proving
            | Phase::Proved { .. }
            | Phase::Turn { .. }
            | Phase::Landed
            | Phase::Cancelled => false,
        };
        assert_eq!(held, decision == Decision::Hold(Hold::Turn), "{name}");
    }
}

#[test]
fn unknown_merges_are_counted_and_reasked_only_below_the_rounds_bound() {
    use crate::RoundPull;
    let mut f = facts();
    f.round_pull = RoundPull::Open;
    let first = decide(&turn(), &f);
    assert_eq!(first.decision, Decision::Merge { member: 0, candidate: HEAD });
    assert_eq!(first.landing.round.merges, 1);
    f.members[0].merge = Status::Failed;
    let second = decide(&first.landing, &f);
    assert_eq!(second.decision, Decision::Merge { member: 0, candidate: HEAD });
    assert_eq!(second.landing.round.merges, 2);
    let held = decide(&second.landing, &f);
    assert_eq!(held.decision, Decision::Hold(Hold::Turn));
    assert_eq!(held.landing.round.merges, 2);
    f.released = true;
    let released = decide(&held.landing, &f);
    let cleaned = close_round(&released.landing, &f);
    assert_eq!(cleaned.landing.round.merges, 0, "a release starts its next round at zero");
    f.released = false;
    f.round_pull = RoundPull::Unread;
    let unread = decide(&first.landing, &f);
    assert_eq!(unread.decision, Decision::Wait { until: None, on: Awaited::Merge });
    assert_eq!(unread.landing.round.merges, 1);
}
