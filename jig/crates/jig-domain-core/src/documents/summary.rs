//! Count a project's live tasks without constructing task lines (domain/engine/views.md, 7).

use super::{Missing, ProjectSummary, SummaryName, summary_task_bound};
use crate::{Core, Limits};
use alloc::boxed::Box;
use core::cmp::Reverse;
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

// A settings revision can change a running name without saving the task.
pub(crate) fn uses_current_charter_name(row: &tasks::TaskRecord) -> bool {
    match class(row) {
        Class::RunningAgent { .. } => project_name(row).is_none(),
        Class::RunningJob | Class::Other(_) | Class::None => false,
    }
}

pub(crate) fn contribution(core: &Core, row: &tasks::TaskRecord) -> Option<Contribution> {
    match class(row) {
        Class::RunningAgent { charter } => Some(Contribution::Running(Box::from(match project_name(row) {
            Some(name) => name,
            None => agent_name(core, charter),
        }))),
        Class::RunningJob => Some(Contribution::Running(Box::from(b"job".as_slice()))),
        Class::Other(contribution) => Some(contribution),
        Class::None => None,
    }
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

enum Class {
    RunningAgent { charter: u32 },
    RunningJob,
    Other(Contribution),
    None,
}

fn class(row: &tasks::TaskRecord) -> Class {
    use tasks::{Active, Executor, Phase};
    let running = match row.executor() {
        Executor::Agent { charter } => Class::RunningAgent { charter },
        Executor::Job { .. } => Class::RunningJob,
        Executor::Procedure { .. } | Executor::Person(_) => return Class::None,
    };
    Class::Other(match row.phase {
        Phase::Active(Active::Idle) => Contribution::Idle,
        Phase::Active(Active::Due | Active::BackingOff { .. }) => Contribution::Queued,
        Phase::Active(Active::Preparing | Active::Claimed { .. } | Active::Running { .. }) => return running,
        Phase::Waiting => Contribution::Waiting,
        Phase::Closing(_) => Contribution::Closing,
        Phase::Held { why: tasks::Hold::Placed { .. }, .. } => Contribution::Paused,
        Phase::Held { .. } => Contribution::Stuck,
        Phase::Ended(_) => return Class::None,
    })
}

fn project_name(row: &tasks::TaskRecord) -> Option<&[u8]> {
    match row.scope() {
        Some(tasks::CharterRef::Project(name)) => Some(name),
        Some(tasks::CharterRef::Composed { .. }) | None => None,
    }
}

fn agent_name(core: &Core, charter: u32) -> &[u8] {
    if let Some(charter) = core.charter(charter)
        && let Some(name) = &charter.name
    {
        return name;
    }
    b"agent"
}
