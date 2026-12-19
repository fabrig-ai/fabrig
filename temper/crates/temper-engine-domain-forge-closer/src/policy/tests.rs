use super::*;

mod closes;

fn facts() -> Facts {
    Facts {
        report: ReportRead::Read(ReportFields::empty()),
        goal_branch: true,
        acceptance: None,
        landing_acceptance: None,
        land_made: false,
        close_job: CloseJob::Declared,
        catch_up: None,
        pending: false,
        landed: Box::new([9, 12]),
        landing: Some(LandingCheck::HeldBranch { head: [1; 32] }),
        child: Child::Pending,
        landing_child: Child::Pending,
        released: false,
        close_ended: 1,
        land_ended: 1,
        bound: 1,
    }
}

fn unaccepted() -> Facts {
    let mut f = facts();
    f.close_job = CloseJob::Undeclared;
    f.acceptance = Some(Acceptance {
        stands: AcceptanceStands::Held,
        head: Some([1; 32]),
        set: Box::new([1]),
        left: Box::new([1]),
    });
    f
}

#[test]
fn a_left_line_holds_before_acceptance() {
    let mut f = unaccepted();
    f.report = ReportRead::Read(ReportFields { left: Some(b"work left".as_slice().into()), asked: None });
    let after = step(&Closer::new(), &f);
    assert_eq!(after.decision, Decision::HoldReport);
    assert_eq!(after.closer.acceptance, Acceptance::unchecked());
}

#[test]
fn released_acceptance_is_not_checked_again() {
    let f = unaccepted();
    let mut closer = Closer::new();
    closer.acceptance.stands = AcceptanceStands::Released;
    let after = step(&closer, &f);
    assert_eq!(after.decision, Decision::Make(Step::Land));
    assert_eq!(after.closer.acceptance, closer.acceptance);
}

#[test]
fn acceptance_follows_containment_and_precedes_landing_or_reporting() {
    let mut f = unaccepted();
    let closer = Closer::new();
    f.landing = None;
    assert_eq!(step(&closer, &f).decision, Decision::Check);
    for (landing, branch, head) in [
        (Some(LandingCheck::HeldBranch { head: [1; 32] }), true, Some([1; 32])),
        (Some(LandingCheck::Contained { head: [1; 32] }), true, Some([1; 32])),
        (None, false, None),
    ] {
        f.landing = landing;
        f.goal_branch = branch;
        f.acceptance.as_mut().expect("a check").head = head;
        let after = step(&closer, &f);
        assert_eq!(after.decision, Decision::HoldAcceptance);
        assert_eq!(Some(after.closer.acceptance), f.acceptance);
    }
}

#[test]
fn reporting_after_a_land_step_does_not_replace_the_fenced_set() {
    let mut f = unaccepted();
    f.land_made = true;
    f.landing = Some(LandingCheck::Contained { head: [1; 32] });
    let mut closer = Closer::new();
    closer.acceptance = Acceptance { stands: AcceptanceStands::Passed, ..Acceptance::unchecked() };
    let after = step(&closer, &f);
    assert_eq!(after.decision, Decision::Report);
    assert_eq!(after.closer.acceptance, closer.acceptance);
}

fn accepted(stands: AcceptanceStands, head: Option<Commit>, set: &[u32], left: &[u32]) -> Acceptance {
    Acceptance { stands, head, set: set.into(), left: left.into() }
}

#[test]
fn each_step_judges_the_goals_findings_again_unless_the_hold_was_released() {
    use AcceptanceStands::{Held, Passed, Released, Unchecked};
    let head = Some([1; 32]);
    // (what the closer kept, what the step judges now, what the step decides, what the closer keeps)
    let cases = [
        // A claim lands, a finding is returned or a red is cleared: the held check passes at the routing now.
        (Held, accepted(Passed, head, &[], &[]), Decision::Make(Step::Land), accepted(Passed, head, &[], &[])),
        (Unchecked, accepted(Passed, head, &[1], &[]), Decision::Make(Step::Land), accepted(Passed, head, &[1], &[])),
        // A route moved: the hold is judged at the findings left now.
        (Held, accepted(Held, head, &[2], &[2]), Decision::HoldAcceptance, accepted(Held, head, &[2], &[2])),
        (Passed, accepted(Held, head, &[1], &[1]), Decision::HoldAcceptance, accepted(Held, head, &[1], &[1])),
        // A person's release stands whatever the findings say.
        (Released, accepted(Held, head, &[1], &[1]), Decision::Make(Step::Land), accepted(Released, None, &[], &[])),
    ];
    for (kept, judged, decision, keeps) in cases {
        let mut f = unaccepted();
        f.acceptance = Some(judged);
        let mut closer = Closer::new();
        closer.acceptance = accepted(kept, None, &[], &[]);
        let after = step(&closer, &f);
        assert_eq!((after.decision, after.closer.acceptance), (decision, keeps), "kept {kept:?}");
    }
}

#[test]
fn a_waiting_landing_holds_on_the_findings_its_head_leaves_and_keeps_its_fence_otherwise() {
    use AcceptanceStands::{Held, Passed};
    let head = Some([2; 32]);
    let mut closer = Closer::new();
    closer.landing = Some(9);
    closer.acceptance = accepted(Passed, Some([1; 32]), &[1], &[]);
    for (judged, decision, keeps) in [
        (None, Decision::Wait, closer.acceptance.clone()),
        (Some(accepted(Passed, head, &[1], &[])), Decision::Wait, accepted(Passed, head, &[1], &[])),
        (Some(accepted(Held, head, &[1], &[1])), Decision::HoldAcceptance, accepted(Held, head, &[1], &[1])),
    ] {
        let mut f = unaccepted();
        f.landing_acceptance = judged.clone();
        f.landing_child = Child::Pending;
        let after = step(&closer, &f);
        assert_eq!((after.decision, after.closer.acceptance), (decision, keeps), "judged {judged:?}");
    }
}

#[test]
fn an_acceptance_allows_a_landing_head_only_when_released_or_passed_at_that_head() {
    use AcceptanceStands::{Held, Passed, Released, Unchecked};
    let (one, two) = (Some([1; 32]), Some([2; 32]));
    // (what stands, the head it was judged at, the head the landing is at, whether the landing may go on)
    for (stands, judged, landing, allowed) in [
        (Released, one, two, true),
        (Released, None, None, true),
        (Passed, one, one, true),
        (Passed, one, two, false),
        (Passed, one, None, false),
        (Passed, None, None, false),
        (Held, one, one, false),
        (Unchecked, one, one, false),
    ] {
        assert_eq!(
            accepted(stands, judged, &[], &[]).allows(landing),
            allowed,
            "{stands:?} at {judged:?}, landing at {landing:?}"
        );
    }
}

const OUTDATED_CLOSE: Running = Running { step: Step::Close, change: 20 };
const CATCH_UP: Running = Running { step: Step::CatchUp, change: 21 };
const REQUEST: &[u64] = &[9, 12];

fn outdated_close() -> (Closer, Facts) {
    let mut f = facts();
    f.child = Child::Outdated;
    f.catch_up = Some(REQUEST.into());
    let mut closer = Closer::new();
    closer.closed = Some(f.landed.clone());
    closer.running = Some(OUTDATED_CLOSE);
    (closer, f)
}

#[test]
fn an_outdated_close_catches_up_for_a_new_request() {
    let (mut closer, f) = outdated_close();
    closer.caught_up = Some(Box::new([9]));
    let next = step(&closer, &f);
    assert_eq!(next.decision, Decision::Make(Step::CatchUp));
    assert_eq!(next.closer.running, Some(OUTDATED_CLOSE));
}

#[test]
fn an_outdated_close_waits_for_pending_work() {
    let (closer, mut f) = outdated_close();
    f.pending = true;
    let next = step(&closer, &f);
    assert_eq!(next.decision, Decision::Wait);
    assert_eq!(next.closer, closer);
}

#[test]
fn an_outdated_close_recloses_for_newly_landed_work() {
    let (closer, mut f) = outdated_close();
    f.landed = Box::new([9, 12, 18]);
    assert_eq!(step(&closer, &f).decision, Decision::Make(Step::Close));
}

#[test]
fn an_outdated_close_that_cannot_catch_up_holds_at_once() {
    for (caught_up, request) in [(Some(Box::from(REQUEST)), Some(Box::from(REQUEST))), (None, None)] {
        let (mut closer, mut f) = outdated_close();
        closer.caught_up = caught_up;
        f.catch_up = request;
        f.close_ended = 0;
        let expected = Hold::ClosingStep { step: Step::Close, change: OUTDATED_CLOSE.change };
        let next = step(&closer, &f);
        assert_eq!(next.decision, Decision::Hold(expected.clone()));
        assert_eq!(next.closer.hold, Some(expected));
    }
}

#[test]
fn a_done_catch_up_makes_the_close_again() {
    let (mut closer, mut f) = outdated_close();
    closer.running = Some(CATCH_UP);
    closer.caught_up = Some(REQUEST.into());
    f.child = Child::Done; // The route uses Done for both landed and no change.
    let next = step(&closer, &f);
    assert_eq!(next.decision, Decision::Make(Step::Close));
    assert_eq!(next.closer.running, Some(CATCH_UP));
    assert_eq!(next.closer.caught_up.as_deref(), Some(REQUEST));
}

#[test]
fn an_ended_catch_up_holds_regardless_of_attempts() {
    for bound in [1, 3] {
        let (mut closer, mut f) = outdated_close();
        closer.running = Some(CATCH_UP);
        closer.caught_up = Some(REQUEST.into());
        f.child = Child::Ended { branch: false };
        f.bound = bound;
        let expected = Hold::ClosingStep { step: Step::CatchUp, change: CATCH_UP.change };
        let next = step(&closer, &f);
        assert_eq!(next.decision, Decision::Hold(expected.clone()));
        assert_eq!(next.closer.hold, Some(expected));
    }
}

#[test]
fn a_released_outdated_step_is_made_again_after_work() {
    for running in [OUTDATED_CLOSE, CATCH_UP] {
        let (mut closer, mut f) = outdated_close();
        closer.running = Some(running);
        closer.caught_up = Some(REQUEST.into());
        closer.hold = Some(Hold::ClosingStep { step: running.step, change: running.change });
        f.released = true;
        f.pending = true;
        let next = step(&closer, &f);
        assert_eq!(next.decision, Decision::Wait);
        assert_eq!(next.closer.retry, Some(running.step));
        f.released = false;
        f.pending = false;
        f.landed = Box::new([9, 12, 18]);
        assert_eq!(step(&next.closer, &f).decision, Decision::Make(running.step));
    }
}

#[test]
fn ended_steps_retry_only_below_the_bound_and_not_for_their_branch() {
    // kind, running, branch's reason, ended, pending, containment, decision
    for (kind, running, branch, ended, pending, contains, expected) in [
        (
            Step::Close,
            true,
            false,
            2,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Make(Step::Close),
        ),
        (Step::Close, true, false, 2, true, Some(LandingCheck::HeldBranch { head: [1; 32] }), Decision::Wait),
        (
            Step::Close,
            true,
            false,
            3,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Hold(Hold::ClosingStep { step: Step::Close, change: 20 }),
        ),
        (
            Step::Close,
            true,
            true,
            1,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Hold(Hold::ClosingStep { step: Step::Close, change: 20 }),
        ),
        (Step::Land, true, false, 2, false, None, Decision::Check),
        (
            Step::Land,
            true,
            false,
            2,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Make(Step::Land),
        ),
        (
            Step::Land,
            false,
            false,
            2,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Make(Step::Land),
        ),
        (Step::Land, true, false, 2, true, Some(LandingCheck::HeldBranch { head: [1; 32] }), Decision::Wait),
        (
            Step::Land,
            false,
            false,
            3,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Hold(Hold::ClosingStep { step: Step::Land, change: 20 }),
        ),
        (
            Step::Land,
            true,
            true,
            1,
            false,
            Some(LandingCheck::HeldBranch { head: [1; 32] }),
            Decision::Hold(Hold::ClosingStep { step: Step::Land, change: 20 }),
        ),
        (Step::Land, false, true, 1, false, Some(LandingCheck::Contained { head: [1; 32] }), Decision::Report),
    ] {
        let mut f = facts();
        f.bound = 3;
        f.close_ended = if kind == Step::Close { ended } else { 9 };
        f.land_ended = if kind == Step::Land { ended } else { 9 };
        f.child = Child::Ended { branch };
        f.landing_child = f.child;
        f.pending = pending;
        f.landing = contains;
        let mut c = Closer::new();
        c.closed = Some(f.landed.clone());
        c.running = running.then_some(Running { step: kind, change: 20 });
        c.landing = (kind == Step::Land).then_some(20);
        let s = step(&c, &f);
        assert_eq!(s.decision, expected, "{kind:?}, running {running}, branch {branch}, ended {ended}");
        if s.decision == Decision::Wait && running {
            assert_eq!(s.closer.retry, Some(kind));
            f.pending = false;
            assert_eq!(step(&s.closer, &f).decision, Decision::Make(kind));
        }
        if let Decision::Hold(_) = s.decision {
            f.released = true;
            let released = step(&s.closer, &f);
            assert_eq!(released.decision, Decision::Make(kind));
            assert_eq!(released.closer.hold, None);
        }
    }
}

#[test]
fn an_unread_report_is_read_before_the_next_step() {
    for (goal_branch, closed) in [
        (true, None),
        (true, Some([9, 10])), // New work landed since the previous settlement.
        (true, Some([9, 12])),
        (false, None),
    ] {
        let mut f = facts();
        f.goal_branch = goal_branch;
        f.report = ReportRead::Unread;
        let mut closer = Closer::new();
        if let Some(tasks) = closed {
            closer.closed = Some(Box::new(tasks));
        }
        assert_eq!(step(&closer, &f).decision, Decision::ReadReport);
    }
}

#[test]
fn an_unread_report_waits_while_new_work_is_pending() {
    let mut f = facts();
    f.report = ReportRead::Unread;
    f.pending = true;
    let mut closer = Closer::new();
    closer.closed = Some(Box::new([9]));
    assert_eq!(step(&closer, &f).decision, Decision::Wait);
}

#[test]
fn a_failed_report_read_waits_and_then_asks_again() {
    let mut f = facts();
    f.report = ReportRead::Failed;
    let first = step(&Closer::new(), &f);
    assert_eq!(first.decision, Decision::Wait);
    f.report = ReportRead::Unread;
    assert_eq!(step(&first.closer, &f).decision, Decision::ReadReport);
}

#[test]
fn the_goals_answers_pass_without_holding_the_closer() {
    let mut f = facts();
    let asked = b"Asked: causes\nthe cache was cold".as_slice();
    f.report = ReportRead::Read(ReportFields { left: None, asked: Some(asked.into()) });
    let next = step(&Closer::new(), &f);
    assert_eq!(next.decision, Decision::Make(Step::Close));
    assert_eq!(next.closer.goal_asked.as_deref(), Some(asked));
    assert_eq!(next.closer.goal_left, None);
}

#[test]
fn a_report_holding_the_closer_keeps_both_parts() {
    let mut f = facts();
    let asked = b"Asked: causes\nthe cache was cold".as_slice();
    let left = b"the switch".as_slice();
    f.report = ReportRead::Read(ReportFields { left: Some(left.into()), asked: Some(asked.into()) });
    let held = step(&Closer::new(), &f);
    assert_eq!(held.decision, Decision::HoldReport);
    assert_eq!(held.closer.report_check, ReportCheck::Held);
    assert_eq!(held.closer.goal_left.as_deref(), Some(left));
    assert_eq!(held.closer.goal_asked.as_deref(), Some(asked));
}

#[test]
fn a_released_report_check_can_read_but_not_hold_again() {
    let mut f = facts();
    f.report = ReportRead::Read(ReportFields { left: Some(b"the switch".as_slice().into()), ..ReportFields::empty() });
    let held = step(&Closer::new(), &f);
    assert_eq!(held.decision, Decision::HoldReport);
    f.released = true;
    let released = step(&held.closer, &f);
    assert_eq!(released.decision, Decision::Make(Step::Close));
    f.released = false;
    f.close_job = CloseJob::Undeclared;
    f.report = ReportRead::Unread;
    let read = step(&released.closer, &f);
    assert_eq!(read.decision, Decision::ReadReport);
    f.report =
        ReportRead::Read(ReportFields { left: Some(b"a different switch".as_slice().into()), ..ReportFields::empty() });
    let next = step(&read.closer, &f);
    assert_eq!(next.decision, Decision::Make(Step::Land));
    assert_eq!(next.closer.goal_left.as_deref(), Some(b"a different switch".as_slice()));
}

#[test]
fn close_first_where_the_engine_declares_the_kind() {
    assert_eq!(step(&Closer::new(), &facts()).decision, Decision::Make(Step::Close));
}

#[test]
fn a_close_step_requires_a_declared_kind_and_a_goal_branch() {
    let mut f = facts();
    f.close_job = CloseJob::Undeclared;
    assert_eq!(step(&Closer::new(), &f).decision, Decision::Make(Step::Land));
    f.close_job = CloseJob::Declared;
    f.goal_branch = false;
    assert_eq!(step(&Closer::new(), &f).decision, Decision::Report);
}

#[test]
fn land_after_close_unless_the_base_holds_the_branch() {
    let mut f = facts();
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Land));
    f.landing = Some(LandingCheck::Contained { head: [1; 32] });
    assert_eq!(step(&c, &f).decision, Decision::Report);
}

#[test]
fn no_landing_without_a_goal_branch() {
    let mut f = facts();
    f.goal_branch = false;
    assert_eq!(step(&Closer::new(), &f).decision, Decision::Report);
}

#[test]
fn report_last() {
    let mut f = facts();
    f.landing = Some(LandingCheck::Contained { head: [1; 32] });
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    c.running = Some(Running { step: Step::Land, change: 20 });
    assert_eq!(step(&c, &f).decision, Decision::Wait);
    f.child = Child::Done;
    assert_eq!(step(&c, &f).decision, Decision::Report);
}

#[test]
fn a_step_change_that_ended_without_landing_holds_the_closer() {
    let mut f = facts();
    f.child = Child::Ended { branch: false };
    let mut c = Closer::new();
    c.running = Some(Running { step: Step::Close, change: 20 });
    assert_eq!(step(&c, &f).decision, Decision::Hold(Hold::ClosingStep { step: Step::Close, change: 20 }));
}

#[test]
fn a_release_makes_the_step_change_again() {
    let mut f = facts();
    f.child = Child::Ended { branch: false };
    let mut c = Closer::new();
    c.running = Some(Running { step: Step::Close, change: 20 });
    let c = step(&c, &f).closer;
    f.released = true;
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::Make(Step::Close));
    assert_eq!(s.closer.hold, None);
    assert_eq!(s.closer.running, None);
}

#[test]
fn an_ended_landing_reports_when_the_base_holds_the_branch() {
    for running in [true, false] {
        let mut f = facts();
        f.child = Child::Ended { branch: false };
        f.landing_child = Child::Ended { branch: false };
        f.landing = Some(LandingCheck::Contained { head: [1; 32] });
        let mut c = Closer::new();
        c.closed = Some(f.landed.clone());
        c.landing = Some(20);
        c.running = running.then_some(Running { step: Step::Land, change: 20 });
        let s = step(&c, &f);
        assert_eq!(s.decision, Decision::Report);
        assert_eq!(s.closer.landing, None, "the report names no landing");
        assert_eq!(s.closer.hold, None);
    }
}

#[test]
fn an_ended_landing_holds_when_the_base_does_not_hold_the_branch() {
    for running in [true, false] {
        let mut f = facts();
        f.child = Child::Ended { branch: false };
        f.landing_child = Child::Ended { branch: false };
        let mut c = Closer::new();
        c.closed = Some(f.landed.clone());
        c.landing = Some(20);
        c.running = running.then_some(Running { step: Step::Land, change: 20 });
        assert_eq!(step(&c, &f).decision, Decision::Hold(Hold::ClosingStep { step: Step::Land, change: 20 }));
    }
}

#[test]
fn a_released_landing_reports_or_makes_a_new_landing() {
    for base_holds in [true, false] {
        let mut f = facts();
        f.child = Child::Ended { branch: false };
        f.landing_child = Child::Ended { branch: false };
        f.landing = Some(if base_holds {
            LandingCheck::Contained { head: [1; 32] }
        } else {
            LandingCheck::HeldBranch { head: [1; 32] }
        });
        f.released = true;
        let mut c = Closer::new();
        c.closed = Some(f.landed.clone());
        c.landing = Some(20);
        c.running = Some(Running { step: Step::Land, change: 20 });
        c.hold = Some(Hold::ClosingStep { step: Step::Land, change: 20 });
        let s = step(&c, &f);
        assert_eq!(s.decision, if base_holds { Decision::Report } else { Decision::Make(Step::Land) });
        assert_eq!(s.closer.hold, None);
        assert_eq!(s.closer.running, None);
    }
}

#[test]
fn an_ended_landing_reads_before_deciding_and_keeps_its_release() {
    let mut f = facts();
    f.child = Child::Ended { branch: false };
    f.landing_child = Child::Ended { branch: false };
    f.landing = None;
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    c.landing = Some(20);
    c.running = Some(Running { step: Step::Land, change: 20 });
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::Check);
    assert_eq!(s.closer.hold, None);
    c.hold = Some(Hold::ClosingStep { step: Step::Land, change: 20 });
    f.released = true;
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::Check);
    assert_eq!(s.closer.hold, None);
    assert_eq!(s.closer.retry, Some(Step::Land));
    f.released = false;
    for base_holds in [false, true] {
        f.landing = Some(if base_holds {
            LandingCheck::Contained { head: [1; 32] }
        } else {
            LandingCheck::HeldBranch { head: [1; 32] }
        });
        let s = step(&s.closer, &f);
        assert_eq!(s.decision, if base_holds { Decision::Report } else { Decision::Make(Step::Land) });
        assert_eq!(s.closer.hold, None, "a release never holds again on the ended landing");
    }
}

#[test]
fn a_change_landed_into_the_branch_since_the_close_step_closes_again() {
    let f = facts();
    let mut c = Closer::new();
    c.closed = Some(Box::new([9]));
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Close));
}

#[test]
fn a_branch_moved_past_its_landing_lands_again() {
    let mut f = facts();
    f.child = Child::Done;
    f.landing_child = Child::Done;
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    c.running = Some(Running { step: Step::Land, change: 20 });
    c.landing = Some(20);
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Land));
}

#[test]
fn a_kept_closer_makes_no_new_step() {
    let mut f = facts();
    f.pending = true;
    let c = Closer::new();
    assert_eq!(step(&c, &f).decision, Decision::Wait);
    let mut c = c;
    c.running = Some(Running { step: Step::Close, change: 20 });
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::Wait);
    assert_eq!(s.closer.running, c.running);
}

#[test]
fn an_idle_close_reopens_or_wakes_after_work_ends() {
    const CLOSE: u64 = 20;
    const PREVIOUS_LANDINGS: [u64; 1] = [9]; // The first of the two changes in facts().
    // Pending work, new landings, held on failure, expected decision.
    for (pending, new, held, expected) in [
        (true, true, true, Decision::Wait),
        (true, true, false, Decision::Wait),
        (true, false, true, Decision::Wait),
        (true, false, false, Decision::Wait),
        (false, true, true, Decision::Supersede { change: CLOSE }),
        (false, true, false, Decision::Supersede { change: CLOSE }),
        (false, false, true, Decision::Wait),
        (false, false, false, Decision::Wake { change: CLOSE }),
    ] {
        let mut f = facts();
        f.pending = pending;
        f.child = Child::Idle { held };
        let mut c = Closer::new();
        c.closed = Some(if new { Box::new(PREVIOUS_LANDINGS) } else { f.landed.clone() });
        c.running = Some(Running { step: Step::Close, change: CLOSE });
        let s = step(&c, &f);
        assert_eq!(s.decision, expected, "pending {pending}, new landings {new}, held {held}");
        assert_eq!(s.closer.closed, c.closed);
        let running = if !pending && new { None } else { c.running };
        assert_eq!(s.closer.running, running);
    }
}

#[test]
fn an_idle_close_keeps_running_until_its_undeclared_replacement_is_skipped() {
    const CLOSE: u64 = 20;
    const PREVIOUS_LANDINGS: [u64; 1] = [9]; // The first of the two changes in facts().
    let mut c = Closer::new();
    c.closed = Some(Box::new(PREVIOUS_LANDINGS));
    c.running = Some(Running { step: Step::Close, change: CLOSE });
    let mut f = facts();
    f.child = Child::Idle { held: true };
    f.close_job = CloseJob::Undeclared;
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::SkipClose { change: CLOSE });
    assert_eq!(s.closer.running, c.running);
}

/// An outdated close is rechecked after its catch-up.
#[test]
fn an_outdated_close_catches_up_and_rechecks_when_the_close_kind_is_declared() {
    let mut f = facts();
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    c.running = Some(Running { step: Step::Close, change: 20 });
    f.child = Child::Outdated;

    f.catch_up = Some(f.landed.clone());
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::CatchUp));

    c.running = Some(Running { step: Step::CatchUp, change: 21 });
    f.child = Child::Done;
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Close));
    f.close_job = CloseJob::Undeclared;
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Land));
}

#[test]
fn an_idle_close_cannot_bypass_the_report_hold() {
    const CLOSE: u64 = 20;
    for (closed, after_release) in
        [([9, 10], Decision::Supersede { change: CLOSE }), ([9, 12], Decision::Wake { change: CLOSE })]
    {
        let mut f = facts();
        f.child = Child::Idle { held: false };
        f.report =
            ReportRead::Read(ReportFields { left: Some(b"the switch".as_slice().into()), ..ReportFields::empty() });
        let mut c = Closer::new();
        c.closed = Some(Box::new(closed));
        c.running = Some(Running { step: Step::Close, change: CLOSE });
        let held = step(&c, &f);
        assert_eq!(held.decision, Decision::HoldReport);
        assert_eq!(held.closer.running, c.running);
        f.released = true;
        assert_eq!(step(&held.closer, &f).decision, after_release);
    }
}

#[test]
fn new_work_closes_again_while_the_landing_is_live() {
    let mut f = facts();
    let mut c = Closer::new();
    c.closed = Some(Box::new([9]));
    c.landing = Some(20);
    c.running = Some(Running { step: Step::Land, change: 20 });
    assert_eq!(step(&c, &f).decision, Decision::Make(Step::Close));
    c.running = Some(Running { step: Step::Close, change: 21 });
    c.closed = Some(f.landed.clone());
    f.child = Child::Done;
    assert_eq!(step(&c, &f).decision, Decision::Wait);
}
#[test]
fn a_released_retry_waits_for_dependencies() {
    let mut f = facts();
    f.released = true;
    f.pending = true;
    let mut c = Closer::new();
    c.closed = Some(f.landed.clone());
    c.running = Some(Running { step: Step::Close, change: 20 });
    c.hold = Some(Hold::ClosingStep { step: Step::Close, change: 20 });
    let s = step(&c, &f);
    assert_eq!(s.decision, Decision::Wait);
    assert_eq!(s.closer.hold, None);
    assert_eq!(s.closer.retry, Some(Step::Close));
    f.released = false;
    f.pending = false;
    assert_eq!(step(&s.closer, &f).decision, Decision::Make(Step::Close));
}

#[test]
fn a_plan_only_move_reports_after_a_landed_step() {
    let mut f = facts();
    f.close_job = CloseJob::Undeclared;
    f.landing = Some(LandingCheck::OnlyPlan { head: [7; 32] });
    f.child = Child::Done;
    f.landing_child = Child::Done;
    let mut closer = Closer::new();
    closer.running = Some(Running { step: Step::Land, change: 20 });
    closer.landing = Some(20);
    assert_eq!(step(&closer, &f).decision, Decision::Report);
}
