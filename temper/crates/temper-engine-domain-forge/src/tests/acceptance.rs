//! A goal's routed findings: what the closer's acceptance counts as left, what rechecks it, what a release returns.
use super::*;
use jig_domain_contract::resources::TaskHold;
use jig_domain_core_vocabulary::tasks::Hold as TaskHoldWhy;
use skein_lib::List;
use temper_engine_domain_forge_closer::AcceptanceStands;

const PROJECT: u32 = 1;
const GOAL: u64 = 8;
const OTHER_GOAL: u64 = 9;
const CLOSER: u64 = 20;
const BRANCH: &[u8] = b"temper/8/g8";
const OTHER_BRANCH: &[u8] = b"temper/9/g9";
const REVISION: u64 = 4;

fn finding(number: u32, state: FindingState, goal: Option<u64>) -> Finding {
    let d = domain();
    let mut row = d
        .prepare_file_finding(
            &LIMITS,
            Wall::from_nanos(u64::from(number)),
            Filer::Party(7),
            FileFinding {
                project: PROJECT,
                kind: FindingKind::Qa,
                severity: Severity::High,
                area: None,
                title: b"checkout fails".as_slice().into(),
                body: b"reproduce".as_slice().into(),
                proof: None,
                proof_why: None,
            },
        )
        .unwrap()
        .row;
    row.number = number;
    row.state = state;
    row.goal = goal;
    row
}

fn routed(number: u32, goal: u64) -> Finding {
    finding(number, FindingState::Routed, Some(goal))
}

fn claimed_on(mut row: Finding, branch: &[u8]) -> Finding {
    row.claim = Some(FindingClaim {
        number: row.number,
        change: 30,
        pull: None,
        repository: REPO,
        branch: branch.into(),
        commits: Box::new([]),
        test: None,
        integrated: None,
        sources: Box::new([]),
        missed: Box::new([]),
    });
    row
}

fn red(mut row: Finding, cleared: bool) -> Finding {
    row.kind = FindingKind::Red;
    row.blame = Some(FindingBlame { moved: None, strength: BlameStrength::Owned, landings: Box::new([]) });
    row.cleared = cleared.then_some(FindingCleared { run: 1, at: Wall::from_nanos(1) });
    row
}

fn name(branch: &[u8]) -> Name {
    branch_name(REPO, branch)
}

fn hold(d: &mut Domain, goal: u64, branch: &[u8]) {
    outputs(
        d,
        Event::Restore {
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: name(branch),
                task: goal,
                writer: None,
                drift: None,
            }),
        },
    );
}

fn world(rows: &[Finding]) -> Domain {
    let mut d = fixtures::adopted_domain();
    hold(&mut d, GOAL, BRANCH);
    hold(&mut d, OTHER_GOAL, OTHER_BRANCH);
    for row in rows {
        d.commit_finding(&LIMITS, FindingWrite { row: row.clone(), erase: None }, &mut Queue::uncapped());
    }
    d
}

struct Judged {
    what: &'static str,
    rows: Box<[Finding]>,
    fence: Option<&'static [u32]>,
    set: &'static [u32],
    left: &'static [u32],
}

fn judged(
    what: &'static str,
    rows: Box<[Finding]>,
    fence: Option<&'static [u32]>,
    set: &'static [u32],
    left: &'static [u32],
) -> Judged {
    Judged { what, rows, fence, set, left }
}

#[test]
fn a_goal_is_left_with_the_routed_findings_nothing_claims_on_its_branch_or_clears() {
    let cases = [
        judged("an unclaimed routed finding", Box::new([routed(1, GOAL)]), None, &[1], &[1]),
        judged("a claim on the goal's branch", Box::new([claimed_on(routed(1, GOAL), BRANCH)]), None, &[1], &[]),
        judged(
            "a claim on another goal's branch",
            Box::new([claimed_on(routed(1, GOAL), OTHER_BRANCH)]),
            None,
            &[1],
            &[1],
        ),
        judged(
            "a claim on a branch no goal holds",
            Box::new([claimed_on(routed(1, GOAL), b"temper/8/g7")]),
            None,
            &[1],
            &[1],
        ),
        judged("a cleared red needs no claim", Box::new([red(routed(1, GOAL), true)]), None, &[1], &[]),
        judged("an uncleared red", Box::new([red(routed(1, GOAL), false)]), None, &[1], &[1]),
        judged("a finding routed to another goal", Box::new([routed(1, OTHER_GOAL)]), None, &[], &[]),
        judged("a finding returned to its owner", Box::new([finding(1, FindingState::New, None)]), None, &[], &[]),
        judged(
            "two routed findings, one claimed",
            Box::new([claimed_on(routed(1, GOAL), BRANCH), routed(2, GOAL)]),
            None,
            &[1, 2],
            &[2],
        ),
        judged(
            "a late route stays out of a fenced set",
            Box::new([routed(1, GOAL), routed(2, GOAL)]),
            Some(&[1]),
            &[1],
            &[1],
        ),
        judged("a fenced finding routed elsewhere has left", Box::new([routed(1, OTHER_GOAL)]), Some(&[1]), &[1], &[]),
    ];
    for case in cases {
        let found = world(&case.rows).goal_acceptance(PROJECT, GOAL, case.fence);
        assert_eq!((found.set.as_ref(), found.left.as_ref()), (case.set, case.left), "{}", case.what);
    }
}

fn closer(stands: AcceptanceStands, set: &[u32]) -> CloserRow {
    let mut row = closer::closer(CLOSER, GOAL, false);
    row.closer.acceptance.stands = stands;
    row.closer.acceptance.set = set.into();
    row.closer.acceptance.left = set.into();
    row
}

fn hold_words() -> TaskHold {
    TaskHold { why: TaskHoldWhy::Procedure, entry: None, words: b"held".as_slice().into() }
}

/// The closers the requests ask to be checked again, as (task, project, revision).
fn rechecks(out: &[Request]) -> Box<[(u64, u32, u64)]> {
    let mut asked = List::uncapped();
    for request in out {
        if let Request::RecheckAcceptance { task, project, revision } = request {
            asked.push((*task, *project, *revision)).expect("a few requests");
        }
    }
    asked.into_boxed()
}

/// A finding as a case names it, by what it is: its number, and how the goal's check sees it.
#[derive(Clone, Copy)]
enum Row {
    Routed(u32, u64),
    Returned(u32),
    Claimed(u32),
    Red(u32),
    Cleared(u32),
}

fn built(row: Row) -> Finding {
    match row {
        Row::Routed(number, goal) => routed(number, goal),
        Row::Returned(number) => finding(number, FindingState::New, None),
        Row::Claimed(number) => claimed_on(routed(number, GOAL), BRANCH),
        Row::Red(number) => red(routed(number, GOAL), false),
        Row::Cleared(number) => red(routed(number, GOAL), true),
    }
}

struct Written {
    what: &'static str,
    before: Option<Row>,
    after: Row,
    set: &'static [u32],
    rechecked: bool,
}

const fn written(what: &'static str, before: Option<Row>, after: Row, set: &'static [u32], rechecked: bool) -> Written {
    Written { what, before, after, set, rechecked }
}

#[test]
fn a_finding_write_rechecks_a_closer_held_on_acceptance_when_it_touches_the_goals_findings() {
    let cases = [
        written("a route to the goal", None, Row::Routed(1, GOAL), &[], true),
        written("a route away from the goal", Some(Row::Routed(1, GOAL)), Row::Routed(1, OTHER_GOAL), &[], true),
        written("a return to the owner", Some(Row::Routed(1, GOAL)), Row::Returned(1), &[], true),
        written("a claim on a routed finding", Some(Row::Routed(1, GOAL)), Row::Claimed(1), &[], true),
        written("a run clearing a routed red", Some(Row::Red(1)), Row::Cleared(1), &[], true),
        written(
            "a write to a finding the check fenced",
            Some(Row::Routed(1, OTHER_GOAL)),
            Row::Routed(1, OTHER_GOAL),
            &[1],
            true,
        ),
        written("a route to another goal", None, Row::Routed(1, OTHER_GOAL), &[], false),
        written("a write to a finding of no goal", Some(Row::Returned(2)), Row::Returned(2), &[1], false),
        written(
            "a write to another goal's finding",
            Some(Row::Routed(2, OTHER_GOAL)),
            Row::Routed(2, OTHER_GOAL),
            &[1],
            false,
        ),
    ];
    for case in cases {
        let before: Box<[Finding]> = match case.before {
            Some(row) => Box::new([built(row)]),
            None => Box::new([]),
        };
        let mut d = world(&before);
        d.bind_closer_project(CLOSER, PROJECT);
        outputs(&mut d, Event::Closer { row: closer(AcceptanceStands::Held, case.set) });
        d.task_hold_changed(CLOSER, PROJECT, REVISION, Some(hold_words()));
        let mut out = Queue::uncapped();
        d.commit_finding(&LIMITS, FindingWrite { row: built(case.after), erase: None }, &mut out);
        let expected: &[(u64, u32, u64)] = if case.rechecked { &[(CLOSER, PROJECT, REVISION)] } else { &[] };
        assert_eq!(rechecks(&collected(out)).as_ref(), expected, "{}", case.what);
    }
}

fn after_write(stands: AcceptanceStands, hold: Option<TaskHold>, done: bool) -> Box<[(u64, u32, u64)]> {
    let mut d = world(&[]);
    d.bind_closer_project(CLOSER, PROJECT);
    let mut row = closer(stands, &[1]);
    row.done = done;
    outputs(&mut d, Event::Closer { row });
    if let Some(hold) = hold {
        d.task_hold_changed(CLOSER, PROJECT, REVISION, Some(hold));
    }
    let mut out = Queue::uncapped();
    d.commit_finding(&LIMITS, FindingWrite { row: routed(1, GOAL), erase: None }, &mut out);
    rechecks(&collected(out))
}

#[test]
fn a_finding_write_rechecks_only_a_closer_whose_acceptance_is_held_by_the_procedure() {
    let on_entry = TaskHold { entry: Some(3), ..hold_words() };
    let by_change = TaskHold { why: TaskHoldWhy::Drift, ..hold_words() };
    let asked: &[(u64, u32, u64)] = &[(CLOSER, PROJECT, REVISION)];
    assert_eq!(after_write(AcceptanceStands::Held, Some(hold_words()), false).as_ref(), asked);
    for (what, stands, hold, done) in [
        ("a passed check", AcceptanceStands::Passed, Some(hold_words()), false),
        ("a released check", AcceptanceStands::Released, Some(hold_words()), false),
        ("no hold stands", AcceptanceStands::Held, None, false),
        ("a hold of an outbox entry is no check's", AcceptanceStands::Held, Some(on_entry), false),
        ("another cause's hold", AcceptanceStands::Held, Some(by_change), false),
        ("a finished closer", AcceptanceStands::Held, Some(hold_words()), true),
    ] {
        assert!(after_write(stands, hold, done).is_empty(), "{what}");
    }
}

#[test]
fn releasing_a_held_acceptance_returns_what_it_left_with_the_goals_words_and_nothing_else() {
    let rows = [routed(1, GOAL), routed(2, GOAL), routed(3, OTHER_GOAL), finding(4, FindingState::New, None)];
    let mut d = world(&rows);
    d.bind_closer_project(CLOSER, PROJECT);
    let mut held = closer(AcceptanceStands::Held, &[1, 2]);
    held.closer.acceptance.left = Box::new([1]);
    outputs(&mut d, Event::Closer { row: held.clone() });
    let mut released = held;
    released.closer.acceptance.stands = AcceptanceStands::Released;
    let out = outputs(&mut d, Event::Closer { row: released });
    let mut returned = List::uncapped();
    for request in &out {
        if let Request::ReturnFinding(row) = request {
            returned.push((row.number, row.state, row.goal, row.why.clone(), row.hander)).expect("a few findings");
        }
    }
    let why: Option<Box<[u8]>> = Some(b"goal 8 landed without it".as_slice().into());
    assert_eq!(
        returned.as_slice(),
        [(1, FindingState::New, None, why, None)],
        "only finding 1 was left, and it is no longer routed"
    );
}

#[test]
fn a_closer_that_was_not_held_returns_no_finding() {
    for stands in [AcceptanceStands::Unchecked, AcceptanceStands::Passed] {
        let mut d = world(&[routed(1, GOAL)]);
        d.bind_closer_project(CLOSER, PROJECT);
        outputs(&mut d, Event::Closer { row: closer(stands, &[1]) });
        let out = outputs(&mut d, Event::Closer { row: closer(AcceptanceStands::Released, &[1]) });
        let mut returned = false;
        for request in &out {
            if let Request::ReturnFinding(_) = request {
                returned = true;
            }
        }
        assert!(!returned, "{stands:?}");
    }
}
