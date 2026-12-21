//! A change's story over scripted facts, once run against the fake forge.
use super::*;

const MERGED: [u8; 32] = MERGE;

/// One change step: the machine moves state to state until it has something to say.
fn go(change: &Change, facts: &Facts, heard: &Heard) -> crate::Stepped {
    let mut next = decide(change, facts, heard);
    for _ in 0_u8..6 {
        if next.decision != Decision::None {
            break;
        }
        next = decide(&next.change, facts, heard);
    }
    next
}

fn gate(freshness: Freshness) -> Gate {
    Gate { number: 9, kind: GateKind::Agent, blocking: true, freshness, eager: false }
}

fn report(head: [u8; 32], status: Status) -> Box<[GateReport]> {
    Box::new([GateReport { revision: 0, number: 9, head, status }])
}

/// The facts of a head pushed at `head`, its checks passed.
fn at_head(f: &mut Facts, head: [u8; 32]) {
    f.branch = Some(head);
    f.pull = Pull::Open { head };
    f.ci = Ci { head, status: Status::Passed };
}

/// Step the only change of its queue to its end, merging when it is told to;
/// every decision comes back in order.
fn land(mut c: Change, mut f: Facts) -> Box<[Decision]> {
    f.first = true;
    let mut decisions = skein_lib::List::uncapped();
    for _ in 0_u8..16 {
        let next = go(&c, &f, &heard());
        c = next.change;
        let finished = matches!(next.decision, Decision::Finish { .. });
        if let Decision::Effect(Effect::Merge { .. }) = next.decision {
            f.pull = Pull::Merged { commit: MERGED };
        }
        decisions.push(next.decision).expect("uncapped decisions");
        if finished {
            return decisions.into_boxed();
        }
    }
    panic!("the change never finished: {:?}", decisions.as_slice());
}

fn effects(decisions: &[Decision]) -> usize {
    let mut count = 0_usize;
    for decision in decisions {
        if let Decision::Effect(_) = decision {
            count = count.saturating_add(1);
        }
    }
    count
}

fn delegates_gate(decisions: &[Decision]) -> bool {
    for decision in decisions {
        if let Decision::Delegate(Delegate::Gate { .. }) = decision {
            return true;
        }
    }
    false
}

fn gated(freshness: Freshness) -> Change {
    let mut c = change(State::Gating { head: HEAD, asked: Box::new([]) });
    c.gates = Box::new([gate(freshness)]);
    c
}

fn queued(freshness: Freshness) -> Change {
    let mut c = change(State::Queued { head: HEAD, ready_since: at(100) });
    c.gates = Box::new([gate(freshness)]);
    c.ready_since = Some(at(100));
    c.last_head = Some(HEAD);
    c
}

#[test]
fn a_review_asking_for_changes_repeats_at_the_repaired_head() {
    let mut f = facts();
    let asked = go(&gated(Freshness::Exact), &f, &Heard { delegate: Status::Unknown, ..heard() });
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
    f.gates = report(HEAD, Status::Failed);
    let repair = go(&asked.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Gate(9))));
    // The repair pushes a new head whose checks pass; its review is asked again there.
    f.gates = Box::new([]);
    at_head(&mut f, NEW);
    let again = go(&repair.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(again.decision, Decision::Delegate(Delegate::Gate { number: 9, head: NEW }));
    f.gates = report(NEW, Status::Passed);
    let decisions = land(again.change, f);
    assert_eq!(effects(&decisions), 1, "only the merge writes: {decisions:?}");
    assert!(matches!(decisions.last(), Some(Decision::Finish { merge }) if *merge == MERGED));
}

#[test]
fn a_gate_added_while_queued_takes_the_change_out_until_approved() {
    let mut f = facts();
    f.first = true;
    let out = go(&queued(Freshness::Exact), &f, &heard());
    assert_eq!(out.decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
    assert_eq!(out.change.state, State::Gating { head: HEAD, asked: Box::new([9]) });
    f.gates = report(HEAD, Status::Passed);
    let decisions = land(out.change, f);
    assert_eq!(effects(&decisions), 1, "only the merge writes: {decisions:?}");
}

/// The base moved under a queued change whose review stands: it is updated, then its new head is read.
fn updated(freshness: Freshness, ci: Status) -> (crate::Stepped, Facts) {
    let mut f = facts();
    f.first = true;
    f.contains_base = Status::Failed;
    f.gates = report(HEAD, Status::Passed);
    let update = go(&queued(freshness), &f, &heard());
    assert_eq!(update.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    // The forge's update moves the branch to a head holding the base.
    f.contains_base = Status::Passed;
    at_head(&mut f, NEW);
    f.ci.status = ci;
    let made = Heard { effect: EffectResult::Made, ..heard() };
    (go(&update.change, &f, &made), f)
}

#[test]
fn a_clean_update_keeps_its_review_and_lands_the_new_head() {
    let (seen, f) = updated(Freshness::Clean, Status::Passed);
    assert!(!matches!(seen.decision, Decision::Delegate(_)), "a clean review is carried: {:?}", seen.decision);
    let decisions = land(seen.change, f);
    assert!(!delegates_gate(&decisions), "a clean review is carried: {decisions:?}");
    assert!(decisions.contains(&Decision::Effect(Effect::Merge { head: NEW, base: BASE })), "{decisions:?}");
    assert_eq!(effects(&decisions), 1, "the update was the first write, the merge the second: {decisions:?}");
}

#[test]
fn an_exact_head_approval_is_asked_again_after_a_clean_update() {
    let (seen, _) = updated(Freshness::Exact, Status::Passed);
    assert_eq!(seen.decision, Decision::Delegate(Delegate::Gate { number: 9, head: NEW }));
}

#[test]
fn a_conflicting_update_is_resolved_from_a_merge_in_progress() {
    let mut f = facts();
    f.first = true;
    f.contains_base = Status::Failed;
    f.gates = report(HEAD, Status::Passed);
    let update = go(&queued(Freshness::Clean), &f, &heard());
    assert_eq!(update.decision, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    // The forge could not merge the base: the update left the head where it was.
    let conflict = Heard { effect: EffectResult::Conflict, ..heard() };
    let resolve = go(&update.change, &f, &conflict);
    assert_eq!(resolve.decision, Decision::Delegate(Delegate::Resolve { base: BASE }));
    // The resolution pushes a head holding the base: its review is asked again there.
    f.contains_base = Status::Passed;
    f.gates = Box::new([]);
    at_head(&mut f, NEW);
    let asked = go(&resolve.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Gate { number: 9, head: NEW }));
    f.gates = report(NEW, Status::Passed);
    let decisions = land(asked.change, f);
    assert_eq!(effects(&decisions), 1, "the merge follows the update: {decisions:?}");
}

#[test]
fn a_clean_update_with_broken_ci_is_repaired_as_a_semantic_conflict() {
    let (repair, mut f) = updated(Freshness::Clean, Status::Failed);
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Semantic)));
    // The repair pushes a head whose checks pass; the carried review does not stand there.
    f.ci = Ci { head: MERGE, status: Status::Passed };
    f.branch = Some(MERGE);
    f.pull = Pull::Open { head: MERGE };
    f.gates = Box::new([]);
    let asked = go(&repair.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Gate { number: 9, head: MERGE }));
}

#[test]
fn a_red_head_spends_only_its_repair_allowance() {
    let f = Facts { requester_branch: true, ci: Ci { head: HEAD, status: Status::Failed }, ..facts() };
    let limits = Limits { repairs: 3, ..LIMITS };
    let now = at(1);
    for (used, decision) in [(2, Decision::Delegate(Delegate::Repair(Repair::Ci))), (3, Decision::Hold(Cause::Repairs))]
    {
        let c = Change { repairs: used, ..change(State::Checking { head: HEAD }) };
        let next = step(&c, &f, &heard(), now, &limits);
        assert_eq!(next.decision, decision, "repairs already taken: {used}");
        assert_eq!(next.change.repairs, limits.repairs, "repairs already taken: {used}");
        let state = next.change.state;
        if used < limits.repairs {
            assert_eq!(state, State::Repairing { requested: true, why: Repair::Ci }, "repairs already taken: {used}");
        } else {
            assert_eq!(used, limits.repairs);
            let State::Held { hold, .. } = state else { panic!("repairs already taken: {used}, {state:?}") };
            assert_eq!(hold.cause, Cause::Repairs);
            assert_eq!(hold.since, now);
            assert_eq!(hold.judged, None);
        }
    }
}

#[test]
fn a_failed_ci_head_is_repaired_then_checked_again() {
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    let produced = go(&change(State::Producing { requested: false }), &f, &heard());
    assert_eq!(produced.decision, Decision::Delegate(Delegate::Produce));
    f.branch = Some(HEAD);
    let open = go(&produced.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(open.decision, Decision::Effect(Effect::Open));
    f.pull = Pull::Open { head: HEAD };
    f.ci.status = Status::Failed;
    let repair = go(&open.change, &f, &heard());
    assert_eq!(repair.decision, Decision::Delegate(Delegate::Repair(Repair::Ci)));
    // The repair finishes at a new head, but its CI has not answered yet.
    at_head(&mut f, NEW);
    f.ci.status = Status::Pending;
    let pushed = go(&repair.change, &f, &Heard { delegate: Status::Passed, ..heard() });
    assert_eq!(pushed.change.state, State::Checking { head: NEW });
    assert_eq!(pushed.change.last_head, Some(NEW));
    assert!(matches!(pushed.decision, Decision::Wait { .. }));
    f.ci.status = Status::Passed;
    let decisions = land(pushed.change, f);
    assert_eq!(effects(&decisions), 1, "{decisions:?}");
}

#[test]
fn a_pull_closed_by_someone_else_is_held_then_reopened_on_release() {
    let mut f = facts();
    f.pull = Pull::Closed;
    // The connector keeps the closed pull as the change's drift.
    f.drift = Some(Cause::PullClosed);
    let held = go(&gated(Freshness::Exact), &f, &heard());
    assert_eq!(held.decision, Decision::Hold(Cause::PullClosed));
    assert_eq!(go(&held.change, &f, &heard()).decision, Decision::None, "a held change waits for its release");
    let reopen = go(&held.change, &f, &Heard { released: true, ..heard() });
    assert_eq!(reopen.decision, Decision::Effect(Effect::Reopen));
    // The forge reopens the pull at the same head: its review is asked again there.
    f.pull = Pull::Open { head: HEAD };
    f.drift = None;
    let asked = go(&reopen.change, &f, &heard());
    assert_eq!(asked.decision, Decision::Delegate(Delegate::Gate { number: 9, head: HEAD }));
}
