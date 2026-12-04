//! Count a project's live tasks without constructing task lines (domain/engine/views.md, 7).

use super::{Missing, ProjectSummary, SummaryGroup, SummaryName, SummaryOn, summary_task_bound};
use crate::{Core, Limits, people::Whom};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_domain_core_vocabulary::waits::{WaitKind, WaitObject};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Time, Wall};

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

/// The two independent ways a task can contribute to the census.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) struct Contribution {
    count: Count,
    group: Option<SummaryGroup>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum Count {
    Running(Box<[u8]>),
    Queued,
    Idle,
    None,
}

// A settings revision can change a running name without saving the task.
pub(crate) fn uses_current_charter_name(row: &tasks::TaskRecord) -> bool {
    match class(row) {
        Class::RunningAgent { .. } => project_name(row).is_none(),
        Class::RunningJob | Class::Queued | Class::Idle | Class::None => false,
    }
}

pub(crate) fn contribution(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> Option<Contribution> {
    if let tasks::Phase::Ended(_) = row.phase {
        return None;
    }
    let count = match class(row) {
        Class::RunningAgent { charter } => Count::Running(Box::from(match project_name(row) {
            Some(name) => name,
            None => agent_name(core, charter),
        })),
        Class::RunningJob => Count::Running(Box::from(b"job".as_slice())),
        Class::Queued => Count::Queued,
        Class::Idle => Count::Idle,
        Class::None => Count::None,
    };
    let group = blocked(core, limits, row);
    if count == Count::None && group.is_none() { None } else { Some(Contribution { count, group }) }
}

pub(crate) fn make(core: &Core, limits: &Limits, project: u32, now: Time) -> Snapshot {
    let bound = summary_task_bound(limits);
    let mut names: Map<Box<[u8]>, u32> = Map::with_capacity(bound);
    let mut groups: Map<(bool, SummaryOn), SummaryGroup> = Map::with_capacity(bound);
    let mut counted = Map::with_capacity(bound);
    let mut queued = 0_u32;
    let mut idle = 0_u32;
    for candidate in core.tasks.view_tasks().as_ref() {
        if candidate.project != project {
            continue;
        }
        let row = core.tasks.task(candidate.number).expect("live task view");
        let Some(contribution) = contribution(core, limits, row) else { continue };
        match &contribution.count {
            Count::Running(name) => {
                if let Some(count) = names.get_mut(name) {
                    *count = one_more(*count);
                } else {
                    let previous = names.insert(name.clone(), 1).expect("one name per running task");
                    assert!(previous.is_none(), "new running name");
                }
            }
            Count::Queued => queued = one_more(queued),
            Count::Idle => idle = one_more(idle),
            Count::None => {}
        }
        if let Some(group) = contribution.group {
            let key = (group.held, group.on);
            if let Some(tally) = groups.get_mut(&key) {
                tally.count = one_more(tally.count);
                tally.oldest = tally.oldest.min(group.oldest);
            } else {
                let previous = groups.insert(key, group).expect("at most one group per live task");
                assert!(previous.is_none(), "new blocked group");
            }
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
    let mut blocked = List::with_capacity(groups.len());
    for (_, group) in &groups {
        blocked.push(*group).expect("one entry per group");
    }
    Snapshot { document: ProjectSummary { names: running, queued, idle, groups: blocked }, counted, made: now }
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
    Queued,
    Idle,
    None,
}

fn class(row: &tasks::TaskRecord) -> Class {
    use tasks::{Active, Executor, Phase};
    let active = match row.phase {
        Phase::Active(active) => active,
        Phase::Waiting | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => return Class::None,
    };
    let charter = match row.executor() {
        Executor::Agent { charter } => Some(charter),
        Executor::Job { .. } => None,
        Executor::Procedure { .. } | Executor::Person(_) => return Class::None,
    };
    match active {
        Active::Idle if charter.is_some() => Class::Idle,
        Active::Idle => Class::None,
        Active::Due | Active::BackingOff { .. } => Class::Queued,
        Active::Preparing | Active::Claimed { .. } | Active::Running { .. } => match charter {
            Some(charter) => Class::RunningAgent { charter },
            None => Class::RunningJob,
        },
    }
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

fn blocked(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> Option<SummaryGroup> {
    let wait = crate::runs::waits::read(core, limits, row).waits.first;
    let (held, on, oldest): (bool, SummaryOn, Wall) = if let tasks::Phase::Held { .. } = row.phase {
        let on = match &wait {
            Some(wait) => on(wait.kind, &wait.object),
            None => SummaryOn::Other,
        };
        (true, on, row.changed)
    } else {
        let wait = wait?;
        if wait.task != row.number {
            return None;
        }
        match wait.kind {
            WaitKind::Party | WaitKind::Question | WaitKind::SignOff => {
                (false, on(wait.kind, &wait.object), wait.since)
            }
            WaitKind::Dependency
            | WaitKind::Resource
            | WaitKind::Account
            | WaitKind::Host
            | WaitKind::Delegate
            | WaitKind::News
            | WaitKind::Step
            | WaitKind::Room
            | WaitKind::Turn => return None,
        }
    };
    Some(SummaryGroup { held, on, count: 1, oldest })
}

fn on(kind: WaitKind, object: &WaitObject) -> SummaryOn {
    match kind {
        WaitKind::Party => {
            if let WaitObject::Entry { at, .. } = object {
                return match at {
                    tasks::EscalationHolder::Person(person) => SummaryOn::Whom(Whom::Person(*person)),
                    tasks::EscalationHolder::Role { project, role } => {
                        SummaryOn::Whom(Whom::Role { project: *project, role: *role })
                    }
                    tasks::EscalationHolder::Task(_) => SummaryOn::Other,
                };
            }
            SummaryOn::Other
        }
        WaitKind::SignOff => SummaryOn::SignOff,
        WaitKind::Question
        | WaitKind::Dependency
        | WaitKind::Resource
        | WaitKind::Account
        | WaitKind::Host
        | WaitKind::Delegate
        | WaitKind::News
        | WaitKind::Step
        | WaitKind::Room
        | WaitKind::Turn => SummaryOn::Other,
    }
}
