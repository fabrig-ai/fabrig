//! The two refs of one copy share a durable base (temper/docs/design/domain/copies/README.md, 2).
use super::{Domain, Env, Key, Limits, Name, Request, Stored, emit, goal_branch};
use crate::CopyRecord;
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, Queue};

pub(super) fn is_copy(d: &Domain, name: &Name) -> bool {
    identity(d, name).is_some()
}

fn identity(d: &Domain, name: &Name) -> Option<(u64, u64)> {
    let repository = d.repository(Repository { forge: name.forge, repository: name.repository })?;
    crate::items::copy_branch(name, &repository.prefix)
}

impl Domain {
    /// The holder's base, kept from the first landing tip read until release.
    #[must_use]
    pub fn copy(&self, task: u64) -> Option<&CopyRecord> {
        self.copies.get(&task)
    }

    /// Neither a partly made pair nor a pair still being taken can start a run.
    #[must_use]
    pub fn copy_waiting(&self, task: u64) -> bool {
        let mut confirmed = 0_u32;
        for (name, hold) in &self.holds {
            if hold.task != task || !is_copy(self, name) {
                continue;
            }
            if !known_head(self, name, task) || goal_branch::waiting(self, name) {
                return true;
            }
            confirmed = confirmed.saturating_add(1);
        }
        confirmed == 1
    }
}

pub(super) fn known_head(d: &Domain, name: &Name, task: u64) -> bool {
    let Some(row) = d.copy(task) else { return false };
    let Some(writes) = d.writes.get(name) else { return false };
    row.repository == crate::tag(name.forge, name.repository) && writes.head == Some(row.base)
}

// Serialize the takings, not just their writes: only one can go looking for the base.
pub(super) fn can_start(d: &Domain, name: &Name, task: u64) -> bool {
    let Some((root, owner)) = identity(d, name) else { return false };
    if owner != task || d.releases.contains_key(&task) || known_head(d, name, task) {
        return false;
    }
    for (other, hold) in &d.holds {
        if other != name
            && hold.task == task
            && identity(d, other) == Some((root, owner))
            && goal_branch::waiting(d, other)
        {
            return false;
        }
    }
    true
}

pub(super) fn keep_base(
    d: &mut Domain,
    task: u64,
    repository: Repository,
    base: Commit,
    out: &mut Queue<Request>,
) -> bool {
    if d.copy(task).is_some() {
        return true;
    }
    let row = CopyRecord {
        task,
        repository: crate::tag(repository.forge, repository.repository),
        base,
        copy_head: base,
        offer_head: base,
    };
    if d.copies.insert(task, row).is_err() {
        return false;
    }
    emit(out, Request::Save { release: None, read_afresh: None, record: Stored::Copy(row) });
    true
}

pub(super) fn advance(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    if d.copy(task).is_none() {
        return;
    }
    for (name, hold) in &d.holds {
        if hold.task == task && can_start(d, name, task) {
            goal_branch::start(d, env, name.clone(), None, out);
            return;
        }
    }
}

pub(super) fn end_reads(d: &mut Domain, task: u64) {
    let mut owners = List::with_capacity(d.makings.len());
    for (owner, making) in &d.makings {
        if making.task == task && is_copy(d, &making.name) {
            owners.push(*owner).expect("one owner per making");
        }
    }
    if owners.is_empty() {
        return;
    }
    for owner in owners.into_boxed() {
        goal_branch::drop_making(d, owner);
        super::outage::forget_read(d, owner);
    }
    d.read_line.wake();
}

pub(super) fn released(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    if d.copies.remove(&task).is_some() {
        emit(out, Request::Erase { key: Key::Copy(task) });
    }
}
