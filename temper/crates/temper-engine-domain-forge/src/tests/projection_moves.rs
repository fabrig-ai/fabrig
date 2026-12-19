//! A goal's issue follows its goal, once run against the fake forge.
use super::*;
use jig_domain_contract as contract;
use skein_forge::api::{Answer, Op, Write};
use temper_engine_domain_forge_issues as issues;

const GOAL: u64 = 42;

fn view(goal_text: &str, finished: Option<&str>) -> issues::GoalView {
    let (phase, finished) = match finished {
        Some(words) => (issues::Phase::Done, Some(Box::from(words))),
        None => (issues::Phase::Waiting, None),
    };
    issues::GoalView {
        phase,
        goal: GOAL,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from(goal_text),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished,
    }
}

/// Each projection comes a policy interval after the last.
fn later(entry: u64) -> Env<Limits> {
    let mut clock = env();
    for _ in 0..=entry {
        let interval = clock.limits.issue_policy.interval;
        clock.now = clock.now.saturating_add(interval);
        clock.wall = Wall::from_nanos(clock.wall.as_nanos().saturating_add(interval.as_nanos()));
    }
    clock
}

fn keep(seen: &mut skein_lib::List<Request>, requests: impl IntoIterator<Item = Request>) {
    for request in requests {
        seen.push(request).expect("uncapped requests");
    }
}

/// Project the goal; the engine keeps its effect as the entry it numbers, and the entry commits when `commit`.
fn project(d: &mut Domain, seen: &mut skein_lib::List<Request>, entry: u64, view: issues::GoalView, commit: bool) {
    let mut out = Queue::uncapped();
    step(d, &later(entry), Event::Project { entry, repository: REPO, view }, &mut out);
    for request in collected(out) {
        if let Request::ProjectionEffect { row, entry: kept, .. } = &request {
            let number = kept.number;
            keep(seen, outputs(d, Event::KeepProjection { row: row.clone(), entry: kept.clone() }));
            if commit {
                keep(seen, outputs(d, Event::Committed { entry: number }));
            }
        }
        seen.push(request).expect("uncapped requests");
    }
}

/// Send what the connector has to send, answering each call as the forge would; the writes it made.
fn send(d: &mut Domain, seen: &mut skein_lib::List<Request>) -> Box<[Write]> {
    let mut writes = skein_lib::List::uncapped();
    for _ in 0_u8..24 {
        let mut calls = skein_lib::List::uncapped();
        for request in ready(d) {
            if let Request::Call { call, op, .. } = request {
                calls.push((call, op)).expect("uncapped calls");
            }
        }
        if calls.is_empty() {
            return writes.into_boxed();
        }
        for (call, op) in calls.into_boxed() {
            let answer = match op {
                Op::Read(_) => Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now },
                Op::Write(write) => {
                    let answer = match write {
                        Write::CreateIssue { .. } => Answer::Created(1),
                        Write::Post { .. } => Answer::Commented(1),
                        Write::OpenPull { .. }
                        | Write::Review { .. }
                        | Write::Edit { .. }
                        | Write::SetReviewers { .. }
                        | Write::Close { .. }
                        | Write::Reopen { .. }
                        | Write::Merge { .. }
                        | Write::Update { .. }
                        | Write::Status { .. }
                        | Write::CreateBranch { .. }
                        | Write::Dispatch { .. }
                        | Write::Rerun { .. }
                        | Write::DeleteBranch { .. } => Answer::Done,
                    };
                    writes.push(write).expect("uncapped writes");
                    answer
                }
            };
            keep(seen, fixtures::answer(d, call, Ok(answer)));
        }
    }
    panic!("the connector never went quiet");
}

fn made(seen: &[Request], entry: u64) -> bool {
    let expected = Request::Up(contract::Up::Projections(contract::projections::Up::Outbox {
        entry,
        outcome: contract::effects::OutboxOutcome::Made,
    }));
    seen.contains(&expected)
}

fn count(writes: &[Write], is: fn(&Write) -> bool) -> usize {
    let mut found = 0_usize;
    for write in writes {
        if is(write) {
            found = found.saturating_add(1);
        }
    }
    found
}

#[test]
fn a_goal_issue_is_created_only_after_its_outbox_commit() {
    let mut d = fixtures::adopted_domain();
    let mut seen = skein_lib::List::uncapped();
    project(&mut d, &mut seen, 1, view("Plan", None), false);
    assert!(send(&mut d, &mut seen).is_empty(), "nothing is sent before the entry commits");
    keep(&mut seen, outputs(&mut d, Event::Committed { entry: 1 }));
    let writes = send(&mut d, &mut seen);
    assert!(matches!(writes.as_ref(), [Write::CreateIssue { .. }]), "one creation: {writes:?}");
    assert!(made(seen.as_slice(), 1), "{:?}", seen.as_slice());
    assert!(!d.entries.contains_key(&1), "the settled entry is dropped");
    let row = d.issue(GOAL).expect("committed issue projection");
    assert_eq!(row.number, Some(1));
    assert_eq!(row.pending, None);
}

#[test]
fn a_goals_issue_is_revised_and_closed_as_the_goal_finishes() {
    let mut d = fixtures::adopted_domain();
    let mut seen = skein_lib::List::uncapped();
    let mut writes = skein_lib::List::uncapped();
    for (entry, view) in [(1, view("Plan", None)), (2, view("Revised plan", None))] {
        project(&mut d, &mut seen, entry, view, true);
        for write in send(&mut d, &mut seen) {
            writes.push(write).expect("uncapped writes");
        }
    }
    // The finished goal's projections go on until the issue is closed.
    let finished = view("Revised plan", Some("Accepted"));
    for entry in 3..12 {
        project(&mut d, &mut seen, entry, finished.clone(), true);
        for write in send(&mut d, &mut seen) {
            writes.push(write).expect("uncapped writes");
        }
        if let Some(row) = d.issue(GOAL)
            && row.state.closed
        {
            break;
        }
    }
    let writes = writes.into_boxed();
    assert!(matches!(writes.first(), Some(Write::CreateIssue { .. })), "created first: {writes:?}");
    assert!(count(&writes, |write| matches!(write, Write::Edit { .. })) > 0, "the new plan edits it");
    assert_eq!(count(&writes, |write| matches!(write, Write::Close { .. })), 1, "the finished goal closes it once");
    let row = d.issue(GOAL).expect("the goal's issue");
    assert!(row.state.closed, "{row:?}");
    assert!(!row.failed);
}
