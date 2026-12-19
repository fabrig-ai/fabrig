//! A milestone's projection makes a forge row of its first line and its end, and settles when its feed closes.
use super::super::{Work, forge, milestones, tasks};
use jig_domain_contract::projections::{ProjectionFeed, ProjectionGoal, ProjectionGoalContext, Up as ProjectionUp};
use jig_domain_contract::{Connector, Up};
use skein_lib::{List, Wall, bytes};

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
fn projected(words: &[u8], context: &ProjectionGoalContext, closing: bool) -> (Box<[forge::Event]>, bool) {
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
    let (mut events, mut settled) = (List::uncapped(), false);
    for work in domain.work.into_boxed() {
        if let Work::Forge(event) = work {
            events.push(event).expect("room for test projections");
        } else if let Work::Connector(Connector(_), Up::Projections(ProjectionUp::Settled { goal })) = work {
            assert_eq!(goal, MILESTONE);
            settled = true;
        }
    }
    (events.into_boxed(), settled)
}

fn row(name: &[u8], ended: Option<forge::MilestoneEnd>) -> forge::Event {
    forge::Event::Milestone {
        row: forge::MilestoneRow { project: PROJECT, task: MILESTONE, name: name.into(), last_landing: None, ended },
    }
}

#[test]
fn a_milestones_first_projection_keeps_its_project_and_utf8_name() {
    const NAME_CHARS: usize = 127; // 254 bytes; the next three-byte character does not fit.
    let waiting = context(tasks::Phase::Waiting, endings(0, 0, 0));
    let long_name = bytes::concat(&["é".as_bytes(); NAME_CHARS]);
    let long_words = bytes::concat(&[&long_name, "€\nWords".as_bytes()]);
    let cases: &[(&[u8], &[u8])] = &[
        (b"Store shape\n\nIts words", b"Store shape"),
        (b"Store shape\r\nIts words", b"Store shape"),
        (&long_words, &long_name),
    ];
    for &(words, name) in cases {
        let (events, settled) = projected(words, &waiting, false);
        assert_eq!(events.as_ref(), [row(name, None)], "{words:?}");
        assert!(!settled, "a milestone settles with its feed's close alone");
    }
}

#[test]
fn a_milestones_end_keeps_its_counts_outcome_spend_and_wall() {
    use forge::MilestoneOutcome::{Closed, Complete, Ended};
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
        assert_eq!(events.as_ref(), [row(b"Store shape", expected)], "{phase:?}");
        assert!(settled, "the closing feed settles its milestone: {phase:?}");
    }
}
