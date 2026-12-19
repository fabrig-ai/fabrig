//! Milestones project to rows, not issues.
use super::{Domain, Work, forge, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Up, projections};

fn name(words: &[u8]) -> Box<[u8]> {
    let mut end = 0usize;
    for byte in words {
        if *byte == b'\n' {
            break;
        }
        end = end.checked_add(1).expect("first line within task words");
    }
    let line = words.get(..end).expect("first line");
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    forge::text::fit(line, skein_lib::usize_of(forge::milestones::MILESTONE_NAME_BYTES), b"")
}

pub(super) fn project(
    domain: &mut Domain,
    feed: &jig_domain_core::ProjectionFeed,
    context: Option<&projections::ProjectionGoalContext>,
) -> bool {
    let (is_milestone, ended) = match context {
        Some(row) if tasks::gathering::executor(row.executor) => {
            (true, end(&row.phase, row.ended_delegates, row.phase_since, row.numbers))
        }
        Some(_) => (false, None),
        None => (domain.forge.milestone(feed.goal.number).is_some(), None),
    };
    if !is_milestone {
        return false;
    }
    domain.work.push(Work::Forge(forge::Event::Milestone {
        row: forge::MilestoneRow {
            project: feed.goal.project,
            task: feed.goal.number,
            name: name(&feed.goal.words),
            last_landing: None,
            ended,
        },
    }));
    if feed.closing {
        crate::route::forge_up(domain, Up::Projections(projections::Up::Settled { goal: feed.goal.number }));
    }
    true
}

/// The final task record carries counts, spend and wall that the feed omits.
pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record) {
    let jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)) = record else { return };
    if !tasks::gathering::executor(row.executor()) {
        return;
    }
    domain.work.push(Work::Forge(forge::Event::Milestone {
        row: forge::MilestoneRow {
            project: row.project,
            task: row.number,
            name: name(&row.spec.words),
            last_landing: None,
            ended: end(&row.phase, row.ended_delegates, row.ended_at.expect("ended task wall"), row.numbers),
        },
    }));
}
// The final task record carries counts, spend and wall that the feed omits.
fn end(
    phase: &tasks::Phase,
    counts: tasks::Endings,
    at: skein_lib::Wall,
    numbers: tasks::Numbers,
) -> Option<forge::MilestoneEnd> {
    let outcome = match phase {
        tasks::Phase::Ended(tasks::Ending::Done(_)) => {
            if counts.failed == 0 {
                forge::MilestoneOutcome::Complete
            } else {
                forge::MilestoneOutcome::Ended
            }
        }
        tasks::Phase::Ended(tasks::Ending::Failed { .. }) => forge::MilestoneOutcome::Ended,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) => forge::MilestoneOutcome::Closed,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
            return None;
        }
    };
    Some(forge::MilestoneEnd {
        at,
        outcome,
        done: counts.done,
        failed: counts.failed,
        closed: counts.cancelled,
        spent: numbers.spent.checked_add(numbers.spent_below).expect("task accounting fits"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::Wall;

    const AT: Wall = Wall::from_nanos(77);
    // Two goals done, one failed, and nothing cancelled: the counts a milestone ends with.
    const COUNTS: tasks::Endings = tasks::Endings { done: 2, failed: 1, cancelled: 0 };
    // What the milestone itself spent, and what the goals below it settled into it.
    const NUMBERS: tasks::Numbers = tasks::Numbers { budget: 400, spent: 4, spent_below: 5, reserved: 3 };

    fn done() -> tasks::Phase {
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: b"concluded".as_slice().into(),
        }))
    }

    fn cancelled() -> tasks::Phase {
        tasks::Phase::Ended(tasks::Ending::Cancelled {
            by: tasks::Party::Person(1),
            at: AT,
            reason: Box::new([]),
            result: None,
        })
    }

    #[test]
    fn an_ended_gathering_keeps_its_counts_and_the_spend_of_itself_and_below_by_how_it_ended() {
        let all_done = tasks::Endings { done: 3, failed: 0, cancelled: 0 };
        for (phase, counts, outcome) in [
            (done(), all_done, forge::MilestoneOutcome::Complete),
            (done(), COUNTS, forge::MilestoneOutcome::Ended),
            (
                tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::new([]) }),
                COUNTS,
                forge::MilestoneOutcome::Ended,
            ),
            (cancelled(), COUNTS, forge::MilestoneOutcome::Closed),
        ] {
            let ended = end(&phase, counts, AT, NUMBERS).expect("an ended gathering has its end");
            assert_eq!(
                ended,
                forge::MilestoneEnd {
                    at: AT,
                    outcome,
                    done: counts.done,
                    failed: counts.failed,
                    closed: counts.cancelled,
                    // Its own spend 4 and the 5 settled below it, never its reserved 3.
                    spent: 9,
                },
                "{phase:?}"
            );
        }
    }

    #[test]
    fn a_gathering_not_ended_has_no_end_whatever_it_has_counted() {
        for phase in [
            tasks::Phase::Waiting,
            tasks::Phase::Active(tasks::Active::Idle),
            tasks::Phase::Held {
                was: tasks::Was::Active(tasks::Active::Idle),
                why: tasks::Hold::Deadline,
                source: None,
            },
        ] {
            assert_eq!(end(&phase, COUNTS, AT, NUMBERS), None, "{phase:?}");
        }
    }
}
