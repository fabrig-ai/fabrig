//! The landing check at a goal's own or prepared head.
use super::*;

const GOAL: u64 = 7;
const SOURCE: &[u8] = b"temper/7/g7";
const SOURCE_HEAD: Commit = [7; 32];
const PLAN: &[u8] = b".goal";

fn hold_branch(d: &mut Domain, branch: &[u8], at: Commit, dot_goal: DotGoal) {
    let name = branch_name(REPO, branch);
    outputs(
        d,
        Event::Restore { record: Stored::BranchHead(BranchHead { name: name.clone(), commit: at, owned: true }) },
    );
    outputs(
        d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name,
                task: GOAL,
                writer: None,
                design_writers: Box::new([]),
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal,
                drift: None,
            }),
        },
    );
}

fn held(d: &mut Domain, dot_goal: DotGoal) {
    let branch = d.change(CHANGE).expect("fixture change").branch.clone();
    hold_branch(d, &branch, HEAD, dot_goal);
}

fn prepared(d: &mut Domain, base: Commit) {
    hold_branch(d, SOURCE, SOURCE_HEAD, DotGoal::Goal);
    let row = d.changes.get_mut(&CHANGE).expect("fixture change");
    row.goal = Some(GOAL);
    row.source = Some(SOURCE.into());
    row.source_head = Some(SOURCE_HEAD);
    row.prepared_base = Some(base);
}

fn no_method(d: &mut Domain, base: Commit) -> Box<[Request]> {
    file_read(d, HEAD, b".temper", Err(Error::Missing));
    file_read(d, base, b".temper", Err(Error::Missing))
}

fn plan(d: &mut Domain, at: Commit, holds: bool) -> Box<[Request]> {
    if holds {
        // A non-directory root entry also counts.
        file_read(d, at, PLAN, Ok(Answer::File { head: at, path: PLAN.into(), bytes: Box::new([]), truncated: false }))
    } else {
        file_read(d, at, PLAN, Err(Error::Missing))
    }
}

fn still_reading(requests: &[Request]) {
    for request in requests {
        assert!(!matches!(request, Request::ChangeDecision { .. }), "{request:?}");
    }
}

fn pass(base: Commit, temper: bool) -> TemperDirCheck {
    TemperDirCheck::GoalPassed { head: HEAD, base, tree: HEAD, temper, ci: CiEvidence::default() }
}

#[test]
fn goal_coverage_is_limited_to_goal_owned_landing_branches() {
    for ownership in
        [None, Some(DotGoal::Project), Some(DotGoal::Documents), Some(DotGoal::Unrecorded), Some(DotGoal::Goal)]
    {
        let mut d = fixture(first(), Way::Queue, b"main");
        if let Some(ownership) = ownership {
            held(&mut d, ownership);
        }
        gather(&mut d, BASE, Status::Passed);
        let method = no_method(&mut d, BASE);
        if ownership == Some(DotGoal::Goal) {
            still_reading(&method);
            plan(&mut d, HEAD, false);
            merged(&plan(&mut d, BASE, false), BASE, pass(BASE, false));
        } else {
            merged(&method, BASE, TemperDirCheck::Uncovered);
        }
        assert!(d.steps.is_empty());
    }
}

#[test]
fn a_held_goal_landing_ends_without_repair_for_a_plan_at_either_tip() {
    for (head, base, at) in [(true, false, HEAD), (false, true, BASE), (true, true, HEAD)] {
        let mut d = fixture(first(), Way::Queue, b"main");
        held(&mut d, DotGoal::Goal);
        gather(&mut d, BASE, Status::Passed);
        no_method(&mut d, BASE);
        plan(&mut d, HEAD, head);
        assert_eq!(decision(&plan(&mut d, BASE, base)).0, Decision::NoChange);
        let row = d.change(CHANGE).expect("fixture change");
        let words = skein_lib::bytes::concat(&[
            b"the goal's branch at ", commit_text(&at).get(..12).expect("short commit"),
            b" holds .goal/, which a landing of the branch itself would land: its landing is made again, by a prepared head.",
        ]);
        assert_eq!(row.change.state, policy::State::NoChange { words });
        assert_eq!(row.change.repairs, 0);
    }
}

#[test]
fn prepared_goal_landing_uses_the_base_judged_by_the_check() {
    for (head, base, prepared_base, released, expected) in [
        (false, false, MOVED, false, Decision::Effect(Effect::Merge { head: HEAD, base: BASE })),
        (true, false, MOVED, false, Decision::Delegate(Delegate::Head { before: HEAD })),
        (true, true, BASE, false, Decision::Hold(policy::Cause::GoalBase)),
        (true, true, BASE, true, Decision::Effect(Effect::Merge { head: HEAD, base: BASE })),
        (true, true, MOVED, true, Decision::Delegate(Delegate::Head { before: HEAD })),
    ] {
        let mut d = fixture(first(), Way::Queue, b"main");
        prepared(&mut d, prepared_base);
        d.changes.get_mut(&CHANGE).expect("fixture change").goal_base_released = released;
        gather(&mut d, BASE, Status::Passed);
        no_method(&mut d, BASE);
        plan(&mut d, HEAD, head);
        let done = plan(&mut d, BASE, base);
        let (choice, evidence) = decision(&done);
        assert_eq!(choice, expected);
        let row = d.change(CHANGE).expect("fixture change");
        assert_eq!(row.change.repairs, 0);
        if let Decision::Delegate(Delegate::Head { .. }) = choice {
            assert_eq!((row.source_head, row.prepared_base), (Some(SOURCE_HEAD), Some(BASE)));
            assert_eq!(row.change.state, policy::State::Producing { requested: true });
        } else if choice == Decision::Hold(policy::Cause::GoalBase) {
            assert_eq!(evidence.expect("hold has base evidence").base_tip, BASE);
            outputs(&mut d, Event::ReleaseChange { task: CHANGE, release: None });
            assert!(d.change(CHANGE).expect("fixture change").goal_base_released);
        } else {
            merged(&done, BASE, pass(BASE, false));
        }
    }
}

#[test]
fn a_failed_goal_probe_waits_and_a_joint_pass_needs_both_checks_again_at_a_new_base() {
    let mut d = fixture(gating(), Way::Turn, b"main");
    held(&mut d, DotGoal::Goal);
    gather(&mut d, BASE, Status::Passed);
    good_probe(&mut d, BASE);
    let waiting = file_read(&mut d, HEAD, PLAN, Err(Error::Forbidden));
    assert!(matches!(decision(&waiting).0, Decision::Wait { until: Some(_) }));
    assert_eq!(d.change(CHANGE).expect("fixture change").change.repairs, 0);
    gather(&mut d, BASE, Status::Passed);
    plan(&mut d, HEAD, false);
    let goal_read = plan(&mut d, BASE, false);
    still_reading(&goal_read);
    walk_change(&mut d, BASE, WAYS, true);
    good_root(&mut d);
    let requests = good_tree(&mut d);
    assert_eq!(decision(&ready_after_owner_signed(&mut d, &requests, HEAD)).0, Decision::Ready);

    // A new step for the same immutable pair needs neither probe nor judgement read.
    d.changes.get_mut(&CHANGE).expect("fixture change").change.state = gating();
    let requests = gather(&mut d, BASE, Status::Passed);
    assert_eq!(decision(&ready_after_owner_signed(&mut d, &requests, HEAD)).0, Decision::Ready);

    let row = d.changes.get_mut(&CHANGE).expect("fixture change");
    row.change.state = first();
    row.change.way = Way::Queue;
    gather(&mut d, MOVED, Status::Passed);
    good_probe(&mut d, MOVED);
    plan(&mut d, HEAD, false);
    plan(&mut d, MOVED, false);
    walk_change(&mut d, MOVED, WAYS, true);
    let requests = good_tree(&mut d);
    merged(&ready_after_owner_signed(&mut d, &requests, HEAD), MOVED, pass(MOVED, true));
}

#[test]
fn a_restored_ready_goal_member_must_pass_before_joining() {
    let mut d = fixture(policy::State::Ready { head: HEAD, ready_since: env().wall }, Way::Turn, b"main");
    held(&mut d, DotGoal::Goal);
    status::rebuild_queues(&mut d, &LIMITS, &mut Queue::uncapped());
    assert!(d.waiting_changes(REPO, b"main").is_empty());
    assert_eq!(queued(&d), 0, "unchecked goal members are out of the queue");
    gather(&mut d, BASE, Status::Passed);
    no_method(&mut d, BASE);
    plan(&mut d, HEAD, false);
    assert!(d.waiting_changes(REPO, b"main").is_empty());
    plan(&mut d, BASE, false);
    assert_eq!(d.waiting_changes(REPO, b"main").len(), 1);
    assert_eq!(queued(&d), 1, "the checked goal member now counts");
}

fn queued(d: &Domain) -> u32 {
    let scope = jig_domain_people::ApplicationScope::Project(5);
    let Some(Document::Status(status)) = d.document(status_subject(5), scope, 1, env().wall, &LIMITS) else {
        panic!("status")
    };
    let changes = d.changes_view(5, env().wall, &LIMITS).unwrap();
    let mut count = changes.more;
    for queue in &changes.queues {
        count = count.checked_add(u32::try_from(queue.changes.len()).unwrap()).unwrap();
    }
    assert_eq!(status.queued, count);
    status.queued
}
