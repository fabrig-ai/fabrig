//! A goal's close as its report and its new work steer it.
use super::super::*;

const LEFT: &[u8] = b"the switch, not yet cut.";

fn read(left: &[u8]) -> ReportRead {
    ReportRead::Read(ReportFields { left: Some(left.into()), asked: None })
}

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
        landed: Box::new([9]),
        landing: Some(LandingCheck::HeldBranch { head: [1; 32] }),
        child: Child::Pending,
        landing_child: Child::Pending,
        released: false,
        close_ended: 0,
        land_ended: 0,
        bound: 3,
    }
}

#[test]
fn a_released_report_hold_waits_for_the_work_cut_instead_and_reads_the_report_again() {
    let mut f = facts();
    f.report = read(LEFT);
    let held = step(&Closer::new(), &f);
    assert_eq!(held.decision, Decision::HoldReport);

    // The goal released the closer and made the change it left: nothing is closed or landed while it is live.
    f.released = true;
    f.pending = true;
    let waiting = step(&held.closer, &f);
    assert_eq!(waiting.decision, Decision::Wait);
    assert_eq!(waiting.closer.report_check, ReportCheck::Released);

    // The change landed and the report, read again, no longer names work left: the close goes on.
    f.released = false;
    f.pending = false;
    f.landed = Box::new([9, 12]);
    f.report = ReportRead::Unread;
    let reading = step(&waiting.closer, &f);
    assert_eq!(reading.decision, Decision::ReadReport);
    f.report = ReportRead::Read(ReportFields::empty());
    let closing = step(&reading.closer, &f);
    assert_eq!(closing.decision, Decision::Make(Step::Close));
    assert_eq!(closing.closer.goal_left, None);
}
