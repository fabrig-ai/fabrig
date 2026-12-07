//! Project charter retention (jig/docs/design/domain/engine/project-charters.md, 2–4 and 8).

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{Core, CoreKey, CoreRecord, Key, Limits, Output, ProjectCharters, ProjectChartersFault, Record, Write};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::settings::project_charters::check_followers;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};

type SetKey = (u32, u64);

impl Core {
    /// The project's newest set, or zero where it has not been given one.
    #[must_use]
    pub fn project_charters(&self, project: u32) -> u64 {
        match self.settings.project_charter_sets.range((project, 0)..=(project, u64::MAX)).next_back() {
            Some((key, _)) => key.1,
            None => 0,
        }
    }

    /// A set kept for the project or for its live agent tasks.
    #[must_use]
    pub fn project_charter_set(&self, project: u32, revision: u64) -> Option<&ProjectCharters> {
        self.settings.project_charter_sets.get(&(project, revision))
    }

    pub(crate) fn older_project_charter_sets(&self, project: u32) -> Box<[ProjectCharters]> {
        let newest = self.project_charters(project);
        let mut sets = List::uncapped();
        for (&(_, revision), set) in self.settings.project_charter_sets.range((project, 0)..(project, newest)) {
            if self.tasks.holds_project_charters(project, revision) {
                sets.push(set.clone()).expect("uncapped live charter sets");
            }
        }
        sets.into_boxed()
    }

    pub(crate) fn take_project_charters(
        &mut self,
        env: &Env<Limits>,
        set: ProjectCharters,
        followers: &[Box<[u8]>],
    ) -> Queue<Output> {
        let project = set.project;
        let revision = set.revision;
        let previous = self.project_charters(project);
        if project == 0 || !self.open_project(project) {
            return refused(project, revision, ProjectChartersFault::Unknown);
        }
        if revision <= previous {
            return refused(project, revision, ProjectChartersFault::Stale);
        }
        if let Err(fault) = super::project_charters::check(&set, &env.limits) {
            return refused(project, revision, fault);
        }
        if let Err(fault) = check_followers(followers, &env.limits) {
            return refused(project, revision, fault);
        }
        let mut out = Queue::uncapped();
        // Free an unheld newest slot before inserting its replacement. If it
        // has a holder, the new row takes the project's slot, not the task's.
        if previous != 0 && !self.tasks.holds_project_charters(project, previous) {
            self.erase_project_charters((project, previous), &mut out);
        }
        self.tasks.set_project_charters(project, revision);
        out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(
            super::Record::ProjectCharters(set.clone()),
        ))))));
        assert!(
            self.settings.project_charter_sets.insert((project, revision), set) == Ok(None),
            "project and task slots"
        );
        if !followers.is_empty() {
            self.follow_project_charters(env, project, revision, followers, &mut out);
        }
        self.touch_project_parties(project);
        out
    }

    fn follow_project_charters(
        &mut self,
        env: &Env<Limits>,
        project: u32,
        revision: u64,
        followers: &[Box<[u8]>],
        out: &mut Queue<Output>,
    ) {
        let mut child = Queue::uncapped();
        for number in self.tasks.standing_project_agents(project) {
            let row = self.tasks.task(number).expect("live standing agent");
            let agent = row.agent().expect("standing agent executor");
            let charter = agent.charter;
            let name = match &agent.scope {
                Some(tasks::CharterRef::Project(name)) => Some(name.as_ref()),
                Some(tasks::CharterRef::Composed { .. }) => None,
                None => match self.charter(charter) {
                    Some(newest) => newest.name.as_deref(),
                    None => None,
                },
            };
            let Some(name) = name else { continue };
            if !contains(followers, name) {
                continue;
            }
            let scope = match self.project_charter_words(project, revision, name) {
                Some(words) => {
                    // Following keeps M and its task revision, not the new file's settings name.
                    let keeps = self.charter_at(charter, row.settings.task).expect("held charter version");
                    let overlay = self.overlay_at(charter, row.settings.task);
                    if super::binding::composed_bound(&env.limits, &words.instructions, &words.parts, keeps, overlay)
                        .is_some()
                    {
                        continue;
                    }
                    Some(words.name.clone())
                }
                None => None,
            };
            self.tasks.follow_project_charters(number, scope, env.wall, &mut child);
        }
        if child.is_empty() {
            return;
        }
        let mut routed = crate::routing::task::tag_task_outputs(self, env, child);
        for _ in 0..routed.len() {
            out.push(routed.pop().expect("routed follower output count"));
        }
    }

    pub(crate) fn restore_project_charters(&mut self, limits: &Limits, set: ProjectCharters) -> bool {
        let project = set.project;
        let revision = set.revision;
        let key = (project, revision);
        if project == 0 || revision == 0 || super::project_charters::check(&set, limits).is_err() {
            let _refused = self.start_refuse(crate::start::Failure::Accounting { key: record_key(key) });
            return false;
        }
        // The project policies and task holders have not been read yet. Publish
        // the newest stamp only once those rows have established membership.
        assert!(!self.settings.project_charter_sets.contains_key(&key), "duplicate restored charter set");
        if self.settings.project_charter_sets.insert(key, set).is_err() {
            let limit = self.settings.project_charter_sets.capacity();
            let _refused = self.start_refuse(crate::start::Failure::LiveSet {
                set: crate::start::LiveSet::ProjectCharters,
                key: record_key(key),
                held: u64::from(limit).checked_add(1).expect("row beyond capacity"),
                limit: u64::from(limit),
            });
            return false;
        }
        true
    }

    pub(crate) fn restore_project_charter_stamps(&mut self) {
        for &project in self.projects.numbers() {
            let revision = self.project_charters(project);
            if revision != 0 {
                self.tasks.set_project_charters(project, revision);
            }
        }
    }

    pub(crate) fn release_project_charters(&mut self, project: u32, revision: u64, out: &mut Queue<Output>) {
        if revision != self.project_charters(project) && !self.tasks.holds_project_charters(project, revision) {
            self.erase_project_charters((project, revision), out);
        }
    }

    pub(crate) fn prune_project_charters(&mut self, out: &mut Queue<Output>) {
        let mut unused = List::with_capacity(self.settings.project_charter_sets.len());
        for (&(project, revision), _) in &self.settings.project_charter_sets {
            let newest = self.authority.policy(project).is_some() && revision == self.project_charters(project);
            if !newest && !self.tasks.holds_project_charters(project, revision) {
                unused.push((project, revision)).expect("subset of restored sets");
            }
        }
        for &key in &unused {
            self.erase_project_charters(key, out);
        }
    }

    pub(crate) fn erase_project_charter_sets(&mut self, project: u32, out: &mut Queue<Output>) {
        self.tasks.set_project_charters(project, 0);
        let range = (project, 0)..=(project, u64::MAX);
        for _ in 0..self.settings.project_charter_sets.len() {
            let Some((&key, _)) = self.settings.project_charter_sets.range(range.clone()).next() else { break };
            assert!(!self.tasks.holds_project_charters(key.0, key.1), "project's tasks ended before its rows erase");
            self.erase_project_charters(key, out);
        }
    }

    fn erase_project_charters(&mut self, key: SetKey, out: &mut Queue<Output>) {
        if self.settings.project_charter_sets.remove(&key).is_some() {
            out.push(Output::Port(Request::Write(Write::Erase(record_key(key)))));
        }
    }
}

fn contains(followers: &[Box<[u8]>], name: &[u8]) -> bool {
    for follower in followers {
        if follower.as_ref() == name {
            return true;
        }
    }
    false
}

fn record_key((project, revision): SetKey) -> Key {
    Key::Core(CoreKey::Settings(super::Key::ProjectCharters { project, revision }))
}

pub(crate) fn refused(project: u32, revision: u64, fault: ProjectChartersFault) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Now(Peer::Application(application::Out::ChartersRefused {
        project,
        revision,
        fault,
    }))));
    out
}
