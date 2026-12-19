//! Branch observations, not a pull's delayed head, decide drift.
use super::*;

#[test]
fn a_lagging_pull_waits_with_its_stall_counting_then_takes_the_pushed_head() {
    for way in [crate::Way::Queue, crate::Way::Turn] {
        let mut c = change(State::Opening { requested: true });
        c.way = way;
        let mut f = Facts { pull: Pull::Open { head: NEW }, behind: Some(at(2)), ..facts() };
        let waiting = step(&c, &f, &heard(), at(2), &LIMITS);
        assert_eq!(waiting.decision, Decision::Wait { until: Some(at(32)) });
        assert_eq!(waiting.change, c);
        let stalled = step(&waiting.change, &f, &heard(), at(32), &LIMITS);
        assert_eq!(stalled.decision, Decision::Hold(Cause::Stalled));
        assert_eq!(stalled.change.last_head, Some(HEAD));
        f.pull = Pull::Open { head: HEAD };
        f.behind = None;
        let caught_up = decide(&waiting.change, &f, &heard());
        let expected = match way {
            crate::Way::Queue => State::Checking { head: HEAD },
            crate::Way::Turn => State::Gating { head: HEAD, asked: Box::new([]) },
        };
        assert_eq!(caught_up.change.state, expected);
        assert_eq!(caught_up.decision, Decision::None);
    }
}

#[test]
fn opening_drift_keeps_the_expected_head_even_when_the_pull_agrees_with_the_branch() {
    let c = change(State::Opening { requested: true });
    let f = Facts { branch: Some(NEW), pull: Pull::Open { head: NEW }, drift: Some(Cause::BranchMoved), ..facts() };
    let moved = decide(&c, &f, &heard());
    assert_eq!(moved.decision, Decision::Hold(Cause::BranchMoved));
    assert_eq!(moved.change.last_head, Some(HEAD));
    assert_eq!(
        moved.change.state,
        State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::BranchMoved, at(1)) }
    );
    let mut fresh = change(State::Opening { requested: true });
    fresh.last_head = None;
    assert_eq!(decide(&fresh, &Facts { drift: None, ..f }, &heard()).change.last_head, Some(NEW));
}

#[test]
fn a_release_finding_its_pull_closed_reopens_instead_of_opening() {
    // A general release and a moved branch both keep ownership of their closed pull.
    for (why, was) in
        [(Cause::Stalled, State::Checking { head: HEAD }), (Cause::BranchMoved, State::Opening { requested: true })]
    {
        let c = change(State::Held { was: Box::new(was), hold: crate::Hold::new(why, Wall::EPOCH) });
        let f = Facts { pull: Pull::Closed, ..facts() };
        let lifted = decide(&c, &f, &Heard { released: true, ..heard() });
        assert_eq!(lifted.change.state, State::Reopening { requested: false, retarget: false });
        let reopening = decide(&lifted.change, &f, &heard());
        assert_eq!(reopening.decision, Decision::Effect(Effect::Reopen));
    }
}

#[test]
fn a_step_reading_its_branch_missing_holds_as_deleted_not_moved() {
    let c = change(State::Checking { head: HEAD });
    let missing = decide(&c, &Facts { branch: None, drift: Some(Cause::BranchMissing), ..facts() }, &heard());
    assert_eq!(missing.decision, Decision::Hold(Cause::BranchMissing));
    let moved = decide(&c, &Facts { branch: Some(NEW), drift: Some(Cause::BranchMoved), ..facts() }, &heard());
    assert_eq!(moved.decision, Decision::Hold(Cause::BranchMoved));
}

#[test]
fn a_stale_prepare_is_dropped_without_holding_the_change() {
    let mut c = change(State::Ready { head: HEAD, ready_since: at(0) });
    c.way = crate::Way::Turn;
    let f = Facts { ask: Some(handed(crate::Ask::Prepare { head: NEW, main: BASE })), ..facts() };
    let next = step(&c, &f, &heard(), at(60), &LIMITS);
    assert_eq!(next.decision, Decision::Wait { until: None });
    assert_eq!(next.took, Some(crate::Took::Dropped(17)));
    assert_eq!(next.change, c);
}

#[test]
fn a_branch_at_the_steps_head_is_never_moved() {
    for state in [
        State::Opening { requested: true },
        State::Checking { head: HEAD },
        State::Updating { from: HEAD, base: BASE, ready_since: at(0) },
        State::Preparing { from: HEAD, main: BASE, ready_since: at(0) },
    ] {
        let c = change(state);
        let f = Facts { pull: Pull::Open { head: NEW }, ..facts() };
        assert_ne!(decide(&c, &f, &heard()).decision, Decision::Hold(Cause::BranchMoved), "{:?}", c.state);
    }
}

#[test]
fn a_member_ready_in_its_landing_holds_as_drift_when_another_hand_moves_its_branch() {
    let target = crate::Judgement {
        rule_paths: None,
        landing: 50,
        round: 1,
        pull: 2,
        branch: b"candidate".as_slice().into(),
        base: b"main".as_slice().into(),
        prefix: MERGE,
    };
    for state in [
        State::Ready { head: HEAD, ready_since: at(0) },
        State::Judging { head: HEAD, ready_since: at(0), target, asked: Box::new([9]) },
    ] {
        let mut c = change(state);
        c.way = crate::Way::Turn;
        c.ready_since = Some(at(0));
        let f = Facts { branch: Some(NEW), pull: Pull::Open { head: NEW }, drift: Some(Cause::BranchMoved), ..facts() };
        let moved = decide(&c, &f, &heard());
        assert_eq!(moved.decision, Decision::Hold(Cause::BranchMoved), "{:?}", c.state);
        assert_eq!(moved.change.ready_since, Some(at(0)), "its place in the queue is kept");
        assert_eq!(moved.change.last_head, Some(HEAD));
    }
}
