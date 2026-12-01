//! The set stamped at task creation, and the live agents that hold it
//! (jig/docs/design/domain/engine/project-charters.md, 3 and 4).

use crate::domain::{record, task_mut};
use crate::{CharterRef, Domain, EndedBy, Executor, Request, SessionEnd, Stored, TaskRecord};
use alloc::boxed::Box;
use skein_lib::{List, Map, Queue, Wall};

impl Domain {
    /// Size the parent-supplied newest-set index at construction.
    #[must_use]
    pub fn with_project_charter_capacity(mut self, projects: u32) -> Self {
        assert!(self.project_charters.is_empty(), "set the project bound before supplying sets");
        self.project_charters = Map::with_capacity(projects);
        self
    }

    /// Install the parent's newest revision, or forget an erased project.
    pub fn set_project_charters(&mut self, project: u32, revision: u64) {
        assert!(project != 0, "a set belongs to a project");
        if revision == 0 {
            self.project_charters.remove(&project);
        } else {
            let _previous = self.project_charters.insert(project, revision).expect("bounded project membership");
        }
    }

    pub(crate) fn newest_project_charters(&self, project: u32) -> u64 {
        self.project_charters.get(&project).copied().unwrap_or(0)
    }

    /// Live standing agents that record the project's set rather than a work's.
    #[must_use]
    pub fn standing_project_agents(&self, project: u32) -> Box<[u64]> {
        let mut numbers = List::with_capacity(self.names.len());
        for (&number, _) in &self.names {
            let row = record(self, number).expect("live name");
            if follows_project(row, project) {
                numbers.push(number).expect("one identity per live task");
            }
        }
        numbers.into_boxed()
    }

    /// Move an eligible follower to the newly installed set and end its open session.
    pub fn follow_project_charters(
        &mut self,
        number: u64,
        scope: Option<Box<[u8]>>,
        wall: Wall,
        out: &mut Queue<Request>,
    ) {
        let row = record(self, number).expect("live follower");
        let project = row.project;
        let old = row.charters;
        let newest = self.newest_project_charters(project);
        assert!(follows_project(row, project) && newest > old, "eligible follower of a new set");
        let task = task_mut(self, number).expect("live follower");
        crate::session::end(&mut task.record, wall, SessionEnd::Rules, out);
        task.record.charters = newest;
        task.record.agent_mut().expect("follower is an agent").scope = match scope {
            Some(name) => Some(CharterRef::Project(name)),
            None => None,
        };
        crate::changed::observe(task, wall);
        out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
        forget(self, project, old, out);
        retain(self, project, newest);
    }

    /// Whether an agent task or work still records the named revision.
    #[must_use]
    pub fn holds_project_charters(&self, project: u32, revision: u64) -> bool {
        self.project_charter_holders.contains_key(&(project, revision))
    }
}

fn follows_project(task: &TaskRecord, project: u32) -> bool {
    let agent = match task.executor() {
        Executor::Agent { .. } => true,
        Executor::Person(_) | Executor::Procedure { .. } | Executor::Job { .. } => false,
    };
    task.project == project && task.work == 0 && task.flags.ended_by == EndedBy::Standing && agent
}

fn held_by(task: &TaskRecord) -> Option<(u32, u64)> {
    if task.charters == 0 {
        return None;
    }
    match task.executor() {
        Executor::Agent { .. } => Some((task.project, task.charters)),
        Executor::Person(_) | Executor::Procedure { .. } | Executor::Job { .. } => None,
    }
}

pub(crate) fn hold(domain: &mut Domain, task: &TaskRecord) {
    if let Some((project, revision)) = held_by(task) {
        retain(domain, project, revision);
    }
}

pub(crate) fn retain(domain: &mut Domain, project: u32, revision: u64) {
    if revision == 0 {
        return;
    }
    let key = (project, revision);
    if let Some(count) = domain.project_charter_holders.get_mut(&key) {
        *count = count.checked_add(1).expect("holder count");
    } else {
        let _previous = domain.project_charter_holders.insert(key, 1).expect("at most one set per live agent and work");
    }
}

pub(crate) fn release(domain: &mut Domain, task: &TaskRecord, out: &mut Queue<Request>) {
    if let Some((project, revision)) = held_by(task) {
        forget(domain, project, revision, out);
    }
}

pub(crate) fn forget(domain: &mut Domain, project: u32, revision: u64, out: &mut Queue<Request>) {
    if revision == 0 {
        return;
    }
    let key = (project, revision);
    let count = domain.project_charter_holders.get_mut(&key).expect("set held by live task or work");
    *count = count.checked_sub(1).expect("counted holder");
    if *count == 0 {
        domain.project_charter_holders.remove(&key);
        out.push(Request::ReleasedProjectCharters { project, revision });
    }
}
