//! Index changes belong to the deciding step (jig/docs/design/domain/people/public-reading.md, 7).
use super::{Change, CoreTasks, Entry};
use crate::{Core, Limits, PublicIndexLimits};
use jig_domain_tasks as tasks;

pub(crate) fn restored(core: &mut Core, project: u32) {
    if core.public_project(project) {
        core.public.index_mut().pending(project);
    }
}

pub(crate) fn publish(core: &mut Core, limits: PublicIndexLimits, project: u32) {
    if core.public_project(project) {
        let tasks = CoreTasks { tasks: &core.tasks, projects: &core.projects, changed: None };
        core.public.index_mut().publish(&tasks, &limits, project);
    }
}

pub(crate) fn follow(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord) {
    if !core.public_project(row.project) {
        return;
    }
    let previous = match core.public.index().project(row.project) {
        Some(Entry::Ready(project)) => project.line(row.number),
        Some(Entry::Busy) | None => return,
    };
    let change = match row.phase {
        tasks::Phase::Ended(_) => Change::Ended { task: row.number },
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
            classify(previous, row)
        }
    };
    let tasks = CoreTasks { tasks: &core.tasks, projects: &core.projects, changed: Some(row) };
    core.public.index_mut().follow(&tasks, &limits.public, change);
}

fn classify(previous: Option<&crate::PublicLine>, row: &tasks::TaskRecord) -> Change {
    let Some(previous) = previous else {
        return if row.tracked.is_some() {
            Change::Tracked { task: row.number }
        } else {
            Change::Made { task: row.number }
        };
    };
    let parent = match row.requester {
        tasks::Party::Task(parent) => Some(parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    if previous.parent.is_some() && previous.parent != parent {
        return Change::Moved { task: row.number };
    }
    if previous.priority.is_some() && row.tracked.is_none() {
        return Change::Untracked { task: row.number };
    }
    if previous.priority.is_none() && row.tracked.is_some() {
        return Change::Tracked { task: row.number };
    }
    if previous.priority != row.tracked {
        return Change::Priority { task: row.number };
    }
    Change::Made { task: row.number }
}
