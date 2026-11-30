//! Compose live lines, kept ended lines and exact totals (temper/docs/design/client/forge/parts.md, 3).
use super::{
    Box, Core, CoreRange, Ended, Limits, List, Making, Map, Memory, Phase, Range, TaskLine, core, d, encode, encoded,
    forge, note_load, nothing, tasks, unreadable,
};

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub(super) fn milestone(
    memory: &mut Memory,
    core: &Core,
    forge: &forge::Domain,
    limits: &Limits,
    party: u64,
    row: &TaskLine,
) -> Making {
    let task = row.chip.number;
    let record = core.tasks.task(task);
    match record {
        Some(live) if live.project != row.project => return unreadable(),
        Some(live) if !tasks::gathering::executor(live.executor) => return nothing(),
        Some(_) | None => {}
    }
    let is_live = record.is_some();
    let totals = crate::milestones::read(core, forge, row.project, task);
    let count = match &totals {
        Some(totals) => totals.done.saturating_add(totals.failed).saturating_add(totals.closed),
        None => 0,
    };
    let kept = memory.entry(row.project, task).ended.clone();
    let kept = match kept {
        Some(kept) if (is_live || kept.totals.is_some()) && (totals.is_none() || kept.count == count) => kept,
        Some(_) | None => {
            let Some(live) = core.tasks.task(task) else {
                return Making::Load(
                    Phase::Milestone { project: row.project, task },
                    Range::Core(CoreRange::TaskResult { task }),
                );
            };
            let ended = Ended {
                count,
                loaded: count == 0,
                whole: match live.concluded {
                    Some(concluded) => Some(concluded.at),
                    None => None,
                },
                totals: None,
                lines: List::with_capacity(16),
                oldest_failed: None,
            };
            if count != 0 {
                return delegates(limits, party, row.project, task, ended, 0, None);
            }
            memory.entry(row.project, task).ended = Some(ended.clone());
            ended
        }
    };
    if !kept.loaded {
        return delegates(limits, party, row.project, task, kept, 0, None);
    }
    let Some(mut totals) = totals.or(kept.totals) else { return unreadable() };
    totals.reds = forge.reds_owed(row.project, task);
    let mut ordered = Map::uncapped();
    if let Some(live) = core.tasks.task(task) {
        for goal in &live.delegates {
            let goal = core.tasks.task(*goal).expect("live delegate");
            let Ok(line) = d::task_line(core, limits, party, goal, None) else {
                return unreadable();
            };
            ordered.insert((goal.tracked.is_none(), goal.tracked.unwrap_or(0), goal.number), line).expect("live goals");
        }
    }
    let mut lines = List::with_capacity(16);
    for (_, line) in &ordered {
        if lines.len() == 16 {
            break;
        }
        lines.push(line.clone()).expect("goal prefix");
    }
    for line in &kept.lines {
        if lines.len() == 16 {
            break;
        }
        let mut present = false;
        for live in &lines {
            if live.chip.number == line.chip.number {
                present = true;
                break;
            }
        }
        if !present {
            lines.push(line.clone()).expect("goal prefix");
        }
    }
    let mut goals = List::with_capacity(lines.len());
    for line in lines.into_boxed() {
        let Some(notes) = memory.entry(row.project, line.chip.number).notes.clone() else {
            return note_load(memory, row.project, line.chip.number);
        };
        let headline = match notes.report {
            Some((headline, _)) => Some(headline),
            None => None,
        };
        goals.push((line, headline)).expect("goal prefix");
    }
    let whole = match core.tasks.task(task) {
        Some(live) => match live.concluded {
            Some(concluded) => Some(concluded.at),
            None => None,
        },
        None => kept.whole,
    };
    let attention = super::attention::milestone(core, forge, row, kept.oldest_failed, &totals, limits.tasks.depth);
    encoded(encode::milestone(whole, &totals, goals.as_slice(), attention))
}

fn delegates(
    limits: &Limits,
    party: u64,
    project: u32,
    task: u64,
    ended: Ended,
    page: u32,
    after: Option<core::reads::Position>,
) -> Making {
    let (phase, range) = delegate_read(limits, party, project, task, ended, page, after);
    Making::Joined(phase, range)
}

pub(super) fn delegate_read(
    limits: &Limits,
    party: u64,
    project: u32,
    task: u64,
    ended: Ended,
    page: u32,
    after: Option<core::reads::Position>,
) -> (Phase, Box<core::reads::Range>) {
    (
        Phase::Delegates { project, task, ended, page },
        Box::new(core::reads::Range {
            party,
            scope: core::reads::Scope::Tasks {
                query: d::TaskQuery {
                    project: Some(project),
                    requester: None,
                    root: None,
                    parent: Some(task),
                    label: None,
                    phase: Some(d::PhaseClass::Ended),
                    executor: None,
                    tracked: None,
                    order: d::QueryOrder::Ended,
                    parts: List::with_capacity(0),
                },
            },
            after,
            backwards: true,
            rows: limits.documents.rows,
            bytes: limits.load_bytes,
        }),
    )
}
