//! A milestone's projection makes a forge row of its first line and its end, and settles when its feed closes.
use super::super::{Work, forge, milestones, tasks};
use jig_domain_contract::projections::{ProjectionFeed, ProjectionGoal, ProjectionGoalContext, Up as ProjectionUp};
use jig_domain_contract::{Connector, Up};
use skein_lib::Wall;

const MILESTONE: u64 = 23;
const PROJECT: u32 = 1;

fn context(phase: tasks::Phase, ended_delegates: tasks::Endings) -> ProjectionGoalContext {
    ProjectionGoalContext {
        executor: tasks::Executor::Procedure {
            connector: jig_domain_core::RECURRING,
            code: jig_domain_core::GATHERING,
        },
        phase,
        phase_since: Wall::from_nanos(900),
        ended_delegates,
        numbers: tasks::Numbers { budget: 400, spent: 30, spent_below: 12, reserved: 0 },
    }
}

fn endings(done: u32, failed: u32, cancelled: u32) -> tasks::Endings {
    tasks::Endings { done, failed, cancelled }
}

/// What projecting the milestone's feed gives the forge, and whether the feed's close settles it.
fn projected(words: &[u8], context: &ProjectionGoalContext, closing: bool) -> (Vec<forge::Event>, bool) {
    let executor = tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE };
    let (mut domain, _, _) = crate::tests::live_task(None, executor);
    domain.work.clear();
    let feed = ProjectionFeed {
        goal: ProjectionGoal {
            number: MILESTONE,
            project: PROJECT,
            priority: 1,
            words: words.into(),
            phase: tasks::Phase::Waiting,
        },
        plan: Box::new([]),
        milestones: Box::new([]),
        closing,
    };
    assert!(milestones::project(&mut domain, &feed, Some(context)), "a gathering's feed makes a milestone");
    let (mut events, mut settled) = (Vec::new(), false);
    while let Some(work) = domain.work.pop() {
        match work {
            Work::Forge(event) => events.push(event),
            Work::Connector(Connector(_), Up::Projections(ProjectionUp::Settled { goal })) => {
                assert_eq!(goal, MILESTONE);
                settled = true;
            }
            _ => {}
        }
    }
    (events, settled)
}

fn row(name: &[u8], ended: Option<forge::MilestoneEnd>) -> forge::Event {
    forge::Event::Milestone {
        row: forge::MilestoneRow { project: PROJECT, task: MILESTONE, name: name.into(), last_landing: None, ended },
    }
}

#[test]
fn a_milestones_first_projection_keeps_its_project_and_utf8_name() {
    let waiting = context(tasks::Phase::Waiting, endings(0, 0, 0));
    for (words, name) in [
        (b"Store shape\n\nIts words".to_vec(), b"Store shape".to_vec()),
        (b"Store shape\r\nIts words".to_vec(), b"Store shape".to_vec()),
        (format!("{}€\nWords", "é".repeat(127)).into_bytes(), "é".repeat(127).into_bytes()),
    ] {
        let (events, settled) = projected(&words, &waiting, false);
        assert_eq!(events, [row(&name, None)], "{:?}", String::from_utf8_lossy(&words));
        assert!(!settled, "a milestone settles with its feed's close alone");
    }
}

#[test]
fn a_milestones_end_keeps_its_counts_outcome_spend_and_wall() {
    let report = tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() };
    let ended = |ending| tasks::Phase::Ended(ending);
    let cancelled = tasks::Ending::Cancelled {
        by: tasks::Party::Person(1),
        at: Wall::from_nanos(800),
        reason: b"close".as_slice().into(),
        result: None,
    };
    let failed = tasks::Ending::Failed { reason: b"cannot finish".as_slice().into() };
    let end = |outcome, done, failed, closed| {
        Some(forge::MilestoneEnd { at: Wall::from_nanos(900), outcome, done, failed, closed, spent: 42 })
    };
    use forge::MilestoneOutcome::{Closed, Complete, Ended};
    for (phase, counts, expected) in [
        // Done with every goal done is complete.
        (ended(tasks::Ending::Done(report.clone())), endings(1, 0, 0), end(Complete, 1, 0, 0)),
        // Done with a goal failed has ended short.
        (ended(tasks::Ending::Done(report)), endings(2, 1, 0), end(Ended, 2, 1, 0)),
        (ended(failed), endings(0, 1, 0), end(Ended, 0, 1, 0)),
        (ended(cancelled), endings(0, 0, 1), end(Closed, 0, 0, 1)),
        // A milestone still going has no end.
        (tasks::Phase::Waiting, endings(1, 0, 0), None),
    ] {
        let (events, settled) = projected(b"Store shape", &context(phase.clone(), counts), true);
        assert_eq!(events, [row(b"Store shape", expected)], "{phase:?}");
        assert!(settled, "the closing feed settles its milestone: {phase:?}");
    }
}
