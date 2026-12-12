//! Count a project's live tasks without constructing task lines (jig/docs/design/domain/engine/views.md, 7).

use super::{Missing, ProjectSummary, SummaryName, summary_task_bound};
use crate::{Core, Limits};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_domain_contract::settings::RunNames;
use jig_domain_contract::summary::{Phase, Stage, classify};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Time};

pub(crate) fn admission(core: &Core, party: u64, project: u32) -> Result<(), Missing> {
    if !core.open_project(project) || core.people.role(party, project).is_none() {
        return Err(Missing::NotAllowed);
    }
    Ok(())
}

#[derive(Debug, Hash)]
pub(crate) struct Snapshot {
    pub(crate) document: ProjectSummary,
    // One entry per contributing live task at the time of this making.
    pub(crate) counted: Map<u64, Contribution>,
    pub(crate) made: Time,
}

/// The one bucket a live agent or job contributes to the census.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) enum Contribution {
    Running(Box<[u8]>),
    Queued,
    Idle,
    Waiting,
    Closing,
    Paused,
    Stuck,
}

/// A settings revision can rename the binding of an agent not bound by name.
pub(crate) fn current_charter(row: &tasks::TaskRecord) -> Option<u32> {
    if project_name(row).is_some() {
        return None;
    }
    Some(row.agent()?.charter)
}

pub(crate) fn kind_name<'a>(core: &'a Core, row: &'a tasks::TaskRecord) -> Option<&'a [u8]> {
    match row.phase {
        tasks::Phase::Ended(_) => return None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {}
    }
    let agent = row.agent()?;
    let (binding, runs) = match project_name(row) {
        Some(name) => {
            let runs = match core.project_charter_words(row.project, row.charters, name) {
                Some(charter) => charter.runs.as_ref(),
                None => None,
            };
            (name, runs)
        }
        None => (agent_name(core, agent.charter), None),
    };
    Some(kind_for_binding(core, binding, runs, agent.run.reasons))
}

pub(crate) fn kind_for_binding<'a>(
    core: &'a Core,
    binding: &'a [u8],
    project_runs: Option<&'a RunNames>,
    reasons: tasks::Reasons,
) -> &'a [u8] {
    let mut runs = project_runs;
    if runs.is_none() {
        for entry in &core.settings.configured().agent_run_names {
            if entry.charter.as_ref() == binding {
                runs = Some(&entry.runs);
                break;
            }
        }
    }
    match runs {
        Some(runs) if reasons.meets(tasks::Reasons::FIRST) => &runs.first,
        Some(runs) => &runs.later,
        None => binding,
    }
}

pub(crate) fn contribution(core: &Core, row: &tasks::TaskRecord) -> Option<Contribution> {
    Some(match classify(stage(row))? {
        Phase::Running => Contribution::Running(Box::from(kind_name(core, row).unwrap_or(b"job"))),
        Phase::Queued => Contribution::Queued,
        Phase::Idle => Contribution::Idle,
        Phase::Waiting => Contribution::Waiting,
        Phase::Closing => Contribution::Closing,
        Phase::Paused => Contribution::Paused,
        Phase::Stuck => Contribution::Stuck,
    })
}

pub(crate) fn make(core: &Core, limits: &Limits, project: u32, now: Time) -> Snapshot {
    let bound = summary_task_bound(limits);
    let mut names: Map<Box<[u8]>, u32> = Map::with_capacity(bound);
    let mut counted = Map::with_capacity(bound);
    let mut queued = 0_u32;
    let mut idle = 0_u32;
    let mut waiting = 0_u32;
    let mut closing = 0_u32;
    let mut paused = 0_u32;
    let mut stuck = 0_u32;
    for candidate in core.tasks.view_tasks().as_ref() {
        if candidate.project != project {
            continue;
        }
        let row = core.tasks.task(candidate.number).expect("live task view");
        let Some(contribution) = contribution(core, row) else { continue };
        match &contribution {
            Contribution::Running(name) => {
                if let Some(count) = names.get_mut(name) {
                    *count = one_more(*count);
                } else {
                    let previous = names.insert(name.clone(), 1).expect("one name per running task");
                    assert!(previous.is_none(), "new running name");
                }
            }
            Contribution::Queued => queued = one_more(queued),
            Contribution::Idle => idle = one_more(idle),
            Contribution::Waiting => waiting = one_more(waiting),
            Contribution::Closing => closing = one_more(closing),
            Contribution::Paused => paused = one_more(paused),
            Contribution::Stuck => stuck = one_more(stuck),
        }
        let previous = counted.insert(row.number, contribution).expect("bounded project census");
        assert!(previous.is_none(), "one contribution per live task");
    }
    let mut ordered = Map::with_capacity(names.len());
    for (name, count) in &names {
        let previous = ordered.insert((Reverse(*count), name.as_ref()), ()).expect("one key per name");
        assert!(previous.is_none(), "each name counted once");
    }
    let mut running = List::with_capacity(ordered.len());
    for ((Reverse(count), name), ()) in &ordered {
        running
            .push(SummaryName { name: Box::from(*name), count: *count, mark: kind_mark(core, name) })
            .expect("one entry per name");
    }
    Snapshot {
        document: ProjectSummary { names: running, queued, idle, waiting, closing, paused, stuck },
        counted,
        made: now,
    }
}

fn kind_mark(core: &Core, name: &[u8]) -> u8 {
    if name == b"job" {
        return 0;
    }
    for entry in &core.settings.configured().agent_kind_marks {
        if entry.name.as_ref() == name {
            return entry.mark;
        }
    }
    let mut hash = 2_166_136_261_u32;
    for byte in name {
        hash = (hash ^ u32::from(*byte)).wrapping_mul(16_777_619);
    }
    u8::try_from(hash % 5).expect("remainder below five").saturating_add(1)
}

fn one_more(count: u32) -> u32 {
    count.checked_add(1).expect("bounded by live tasks in the project")
}

fn stage(row: &tasks::TaskRecord) -> Stage {
    use tasks::{Executor, Phase};
    match row.executor() {
        Executor::Agent { .. } | Executor::Job { .. } => match row.phase {
            Phase::Active(active) => Stage::Active(active),
            Phase::Waiting => Stage::Waiting,
            Phase::Closing(_) => Stage::Closing,
            Phase::Held { why, .. } => Stage::Held { placed: why.placed().is_some() },
            Phase::Ended(_) => Stage::Absent,
        },
        Executor::Procedure { .. } | Executor::Person(_) => Stage::Absent,
    }
}

fn project_name(row: &tasks::TaskRecord) -> Option<&[u8]> {
    match row.scope() {
        Some(tasks::CharterRef::Project(name)) => Some(name),
        Some(tasks::CharterRef::Composed { .. }) | None => None,
    }
}

pub(crate) fn agent_name(core: &Core, charter: u32) -> &[u8] {
    if let Some(charter) = core.charter(charter)
        && let Some(name) = &charter.name
    {
        return name;
    }
    b"agent"
}
