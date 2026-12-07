//! Whole reads of each writable repository's landing branch
//! (temper/docs/design/domain/forge/temper-dir.md, 3.1).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Change, Commit, Error, Hint, Read, Repository};
use skein_lib::{Env, List, Map, Queue, Time, Token, bytes, earliest, len_u64};
use temper_protocol_temper_dir::{CI_TOML, Reading};

use crate::{
    Connection, Domain, DotTemperFile, Key, Limits, RepositoryRevision, Request, Stored, effect_words, temper_revision,
};

#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) rows: Map<Repository, RepositoryRevision>,
    provisional: Map<Repository, Token>,
    stamped: Map<Repository, u64>,
    pending: Map<Repository, Pending>,
    owners: Map<Token, Repository>,
    timers: Map<Repository, Timer>,
}

#[derive(Hash, Debug)]
struct Pending {
    owner: Token,
    project: u32,
    branch: Box<[u8]>,
    observed: u64,
    phase: Phase,
    in_flight: bool,
    again: bool,
}

#[derive(Hash, Debug)]
enum Phase {
    Tip { before: Option<Commit> },
    Compare { before: Commit, after: Commit },
    Tree { commit: Commit, reading: Reading },
}

#[derive(Clone, Copy, Hash, Debug)]
struct Timer {
    at: Time,
    // A watch remembers its last tip; a retry reads afresh.
    before: Option<Commit>,
}

impl State {
    pub(crate) fn new(limits: &Limits) -> Self {
        let room = limits.repositories;
        Self {
            rows: Map::with_capacity(room),
            provisional: Map::with_capacity(room),
            stamped: Map::with_capacity(room),
            pending: Map::with_capacity(room),
            owners: Map::with_capacity(room),
            timers: Map::with_capacity(room),
        }
    }

    pub(crate) fn reading(&self, owner: Token) -> bool {
        self.owners.contains_key(&owner)
    }

    #[cfg(test)]
    pub(crate) fn has_pending_read(&self) -> bool {
        !self.pending.is_empty()
    }

    fn observed(&self, repository: Repository) -> u64 {
        match self.rows.get(&repository) {
            Some(row) => row.observed,
            None => 0,
        }
    }
}

impl Domain {
    /// The repository's retained revision, including observations before the first good read.
    #[must_use]
    pub fn repository_revision(&self, repository: Repository) -> Option<&RepositoryRevision> {
        self.repository_revisions.rows.get(&repository)
    }
}

pub(crate) fn writable(d: &Domain, repository: Repository) -> Option<&crate::Repository> {
    let row = d.repository(repository)?;
    if d.is_writable(row, row.project) && !d.repository_revisions.provisional.contains_key(&repository) {
        d.configured(repository.forge)?;
        return Some(row);
    }
    None
}

pub(crate) fn provisional(d: &mut Domain, repository: Repository, request: Token) {
    d.repository_revisions.provisional.insert(repository, request).expect("one mark per adopted repository");
}

pub(crate) fn forget(d: &mut Domain, repository: Repository) {
    d.repository_revisions.provisional.remove(&repository);
}

pub(crate) fn adopted(d: &mut Domain, env: &Env<Limits>, repository: Repository, request: Token) {
    if d.repository_revisions.provisional.get(&repository) != Some(&request) {
        return;
    }
    forget(d, repository);
    if writable(d, repository).is_some() {
        queue(d, env, repository, None, None);
    } else {
        retire(d, repository);
    }
}

pub(crate) fn watches_branch(d: &Domain, repository: Repository, branch: &[u8]) -> bool {
    let Some(row) = writable(d, repository) else { return false };
    row.landing.as_ref() == branch
}

pub(crate) fn landed(d: &mut Domain, env: &Env<Limits>, repository: Repository, branch: &[u8], tip: Option<Commit>) {
    if watches_branch(d, repository, branch) {
        queue(d, env, repository, tip, None);
    }
}

pub(crate) fn restart(d: &mut Domain, env: &Env<Limits>) {
    let mut repositories = List::with_capacity(d.repositories.len());
    for (repository, _) in &d.repositories {
        repositories.push(*repository).expect("one entry per adopted repository");
    }
    for repository in repositories.into_boxed() {
        queue(d, env, repository, None, None);
    }
}

fn queue(d: &mut Domain, env: &Env<Limits>, repository: Repository, tip: Option<Commit>, before: Option<Commit>) {
    if d.stopping {
        return;
    }
    let Some(row) = writable(d, repository) else { return };
    let project = row.project;
    let branch = row.landing.clone();
    let state = &mut d.repository_revisions;
    if let Some(pending) = state.pending.get_mut(&repository) {
        if pending.project == project && pending.branch == branch {
            pending.again = true;
            return;
        }
        state.owners.remove(&pending.owner);
        state.pending.remove(&repository);
    }
    let last = state.stamped.get(&repository).copied().unwrap_or(0).max(state.observed(repository));
    let Some(observed) = last.checked_add(1) else { return };
    let Some(sequence) = d.sequence.checked_add(1) else { return };
    if sequence >= 1_u64 << 60_u32 {
        return;
    }
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 60_u32));
    let phase = match tip {
        Some(commit) => tree(d, env, repository, commit),
        None => Phase::Tip { before },
    };
    let pending = Pending { owner, project, branch, observed, phase, in_flight: false, again: false };
    let state = &mut d.repository_revisions;
    state.timers.remove(&repository);
    state.stamped.insert(repository, observed).expect("one stamp per adopted repository");
    state.owners.insert(owner, repository).expect("one owner per repository read");
    state.pending.insert(repository, pending).expect("one read per adopted repository");
}

fn tree(d: &Domain, env: &Env<Limits>, repository: Repository, commit: Commit) -> Phase {
    let reading =
        crate::workflows::temper_reading(d, env, repository, commit).expect("writable repository is configured");
    Phase::Tree { commit, reading }
}

fn next(d: &Domain) -> Option<Repository> {
    if d.stopping || d.repository_revisions.pending.is_empty() || !d.room_for_revision_read() {
        return None;
    }
    for (repository, read) in &d.repository_revisions.pending {
        // Keep the observation queued, without using a call or retry timer
        // while the forge has yet to connect. Other repositories can proceed.
        if !read.in_flight
            && !d.forge_ended(repository.forge)
            && let Some((Connection::Connected { .. }, _)) = d.connections.get(&repository.forge)
        {
            return Some(*repository);
        }
    }
    None
}

pub(crate) fn ready(d: &Domain) -> bool {
    next(d).is_some()
}

fn current(d: &Domain, repository: Repository, pending: &Pending) -> bool {
    let Some(row) = writable(d, repository) else { return false };
    row.project == pending.project && row.landing == pending.branch
}

pub(crate) fn resume(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(repository) = next(d) else { return };
    let pending = d.repository_revisions.pending.get(&repository).expect("waiting repository read");
    if !current(d, repository, pending) {
        d.repository_revisions.owners.remove(&pending.owner);
        d.repository_revisions.pending.remove(&repository);
        return;
    }
    let pending = d.repository_revisions.pending.get_mut(&repository).expect("waiting repository read");
    let read = match &pending.phase {
        Phase::Tip { .. } => Read::Branch { branch: pending.branch.clone() },
        Phase::Compare { before, after } => Read::Compare { before: *before, after: *after },
        Phase::Tree { reading, .. } => reading.next().expect("an unfinished tree has a next read"),
    };
    pending.in_flight = true;
    let owner = pending.owner;
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let Some(repository) = d.repository_revisions.owners.get(&owner).copied() else { return };
    let mut pending = d.repository_revisions.pending.remove(&repository).expect("owner has a pending read");
    if !pending.in_flight {
        d.repository_revisions.pending.insert(repository, pending).expect("same read place");
        return;
    }
    pending.in_flight = false;
    if !d.stopping && current(d, repository, &pending) {
        if pending.observed > d.repository_revisions.observed(repository)
            && advance(d, env, repository, &mut pending, result, out)
        {
            d.repository_revisions.pending.insert(repository, pending).expect("same read place");
            return;
        }
        d.repository_revisions.owners.remove(&owner);
        if pending.again {
            queue(d, env, repository, None, None);
        }
    } else {
        d.repository_revisions.owners.remove(&owner);
    }
}

// True while the observation needs another answer.
fn advance(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    pending: &mut Pending,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) -> bool {
    match &mut pending.phase {
        Phase::Tip { before } => {
            if let Ok(Answer::Commit(after)) = result {
                if let Some(before) = *before {
                    if before == after {
                        watch(d, env, repository, after);
                        return false;
                    }
                    pending.phase = Phase::Compare { before, after };
                } else {
                    pending.phase = tree(d, env, repository, after);
                }
                return true;
            }
            failed(d, env, repository, pending, None, result, out);
        }
        Phase::Compare { before, after } => {
            let after = *after;
            if let Ok(Answer::Compare { before: from, after: to, changed, files, behind, .. }) = &result
                && from == before
                && *to == after
                && *changed == len_u64(files.len())
                && !temper_revision::touched(Some(files), *behind > 0)
            {
                watch(d, env, repository, after);
                return false;
            }
            pending.phase = tree(d, env, repository, after);
            return true;
        }
        Phase::Tree { commit, reading } => {
            let commit = *commit;
            if reading.take(&result).is_err() {
                failed(d, env, repository, pending, Some(commit), result, out);
            } else if reading.next().is_some() {
                return true;
            } else {
                let verdict = crate::domain::temper_dir::judge_tree(d, repository, reading, &env.limits, Some(reading));
                let judged = if reading.ci_present() == Some(false) {
                    Ok(Box::default())
                } else if let Some(words) = temper_revision::fault_words(&verdict) {
                    Err(words)
                } else {
                    let ci = reading.ci().expect("a faultless ci.toml was read whole");
                    let files: Box<[DotTemperFile]> =
                        Box::new([DotTemperFile { path: bytes::copy_of(CI_TOML), bytes: bytes::copy_of(ci) }]);
                    Ok(files)
                };
                take(d, env, repository, pending, Some(commit), judged, out);
                watch(d, env, repository, commit);
            }
        }
    }
    false
}

fn failed(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    pending: &Pending,
    commit: Option<Commit>,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let words = effect_words::error_words(result.err().unwrap_or(Error::InvalidAnswer));
    take(d, env, repository, pending, commit, Err(words), out);
    if !pending.again {
        arm(d, repository, Timer { at: env.now.saturating_add(env.limits.client.backoff), before: None });
    }
}

fn take(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    pending: &Pending,
    commit: Option<Commit>,
    judged: Result<Box<[DotTemperFile]>, Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    let mut row = d.repository_revisions.rows.remove(&repository).unwrap_or(RepositoryRevision {
        repository,
        project: pending.project,
        number: 0,
        commit: None,
        files: Box::default(),
        observed: 0,
        refused: None,
    });
    row.project = pending.project;
    row.observed = pending.observed;
    let mut taken = false;
    match judged {
        Ok(files) => {
            taken = row.number == 0 || row.files != files || d.refused_checks_revision(repository).is_some();
            if row.number == 0 || row.files != files {
                row.number = row.number.saturating_add(1);
                row.commit = commit;
                row.files = files;
            }
            row.refused = None;
        }
        Err(words) => row.refused = Some(temper_revision::refusal(commit, row.observed, words)),
    }
    d.repository_revisions.rows.insert(repository, row.clone()).expect("one revision per adopted repository");
    out.push(Request::Save { record: Stored::RepositoryRevision(row), read_afresh: None, release: None });
    if taken {
        d.refresh_project_landing(env, pending.project, crate::landing::LandingUpdate::Repository(repository), out);
    }
}

fn arm(d: &mut Domain, repository: Repository, timer: Timer) {
    d.repository_revisions.timers.insert(repository, timer).expect("one timer per adopted repository");
}

fn watch(d: &mut Domain, env: &Env<Limits>, repository: Repository, tip: Commit) {
    if let Some(row) = d.repository_revision(repository)
        && row.ci().is_some()
    {
        arm(d, repository, Timer { at: d.poll_at(env, repository), before: Some(tip) });
    }
}

pub(crate) fn hinted(d: &mut Domain, env: &Env<Limits>, hint: &Hint) {
    let branch = match &hint.change {
        Change::Branch(branch) | Change::BranchMoved { branch, .. } => branch,
        Change::Item(_) | Change::Commit(_) => return,
    };
    if watches_branch(d, hint.repository, branch)
        && let Some(timer) = d.repository_revisions.timers.get_mut(&hint.repository)
        && timer.before.is_some()
    {
        timer.at = timer.at.min(env.now.saturating_add(env.limits.client.hinted));
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Time> {
    let mut next = None;
    for (_, timer) in &d.repository_revisions.timers {
        next = earliest(next, Some(timer.at));
    }
    next
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>) {
    let mut due = List::with_capacity(d.repository_revisions.timers.len());
    for (repository, timer) in &d.repository_revisions.timers {
        if timer.at <= env.now {
            due.push((*repository, timer.before)).expect("one timer per adopted repository");
        }
    }
    for (repository, before) in due.into_boxed() {
        d.repository_revisions.timers.remove(&repository);
        queue(d, env, repository, None, before);
    }
}

fn retire(d: &mut Domain, repository: Repository) {
    let state = &mut d.repository_revisions;
    state.timers.remove(&repository);
    if let Some(pending) = state.pending.remove(&repository) {
        state.owners.remove(&pending.owner);
    }
}

pub(crate) fn key(repository: Repository) -> Key {
    Key::RepositoryRevision { forge: repository.forge, repository: repository.repository }
}

pub(crate) fn erase(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    forget(d, repository);
    retire(d, repository);
    d.repository_revisions.stamped.remove(&repository);
    if d.repository_revisions.rows.remove(&repository).is_some() {
        out.push(Request::Erase { key: key(repository) });
    }
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    let mut repositories = List::with_capacity(d.repository_revisions.rows.len());
    for (repository, row) in &d.repository_revisions.rows {
        if row.project == project {
            repositories.push(*repository).expect("one revision per adopted repository");
        }
    }
    for repository in repositories.into_boxed() {
        erase(d, repository, out);
    }
}
