//! Milestones project to rows, not issues (temper/docs/design/domain/milestones.md, 8).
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

pub(super) fn of(context: &tasks::RunContext, goal: Option<u64>) -> Option<u64> {
    let goal = goal?;
    for (ancestor, parent) in context.lineage.iter().zip(context.lineage.iter().skip(1)) {
        if ancestor.task == goal && tasks::gathering::executor(parent.executor) {
            return Some(parent.task);
        }
    }
    None
}

/// For a branch-holding milestone, its closer reads changes of the whole tree,
/// including application work that has no tracked goal.
pub(super) fn branch_ancestor(domain: &Domain, context: &tasks::RunContext) -> Option<u64> {
    let closer = tasks::EndedBy::Closer(tasks::Closer {
        connector: domain.config.forge_connector,
        code: super::GOAL_CLOSER_CODE,
    });
    for row in &context.lineage {
        if tasks::gathering::executor(row.executor) && row.flags.ended_by == closer {
            return Some(row.task);
        }
    }
    None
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
    if !tasks::gathering::executor(row.executor) {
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
