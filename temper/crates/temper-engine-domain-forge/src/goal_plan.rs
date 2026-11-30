//! Keep a work's documents when it releases, or a legacy goal's plan at its landing
//! (temper/docs/design/domain/documents/README.md, 7; forge/goal-plan.md, 7).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Entry, EntryKind, Error, Read, Repository};
use skein_lib::{Duration, Env, List, Map, Queue, Set, Time, Token, bytes, usize_of};

use crate::{
    ChangeRow, DocumentFile, Domain, GOAL_PLAN_FILE_BYTES, GOAL_PLAN_FILES, GOAL_PLAN_NAME_BYTES,
    GOAL_PLAN_TOTAL_BYTES, KeptDocuments, KeptState, Key, Limits, Request, Stored,
};

const ROOT: &[u8] = b".goal";

#[derive(Debug, Hash)]
pub(crate) struct State {
    pub(crate) rows: Map<u64, KeptDocuments>,
    unsaved: Set<u64>,
    pending: Map<u64, Pending>,
    flight: Option<(Token, u64)>,
}

#[derive(Debug, Hash)]
struct Pending {
    files: Option<Files>,
    wait: Option<Time>,
    backoff: Option<Duration>,
}

#[derive(Debug, Hash)]
struct Files {
    names: Map<Box<[u8]>, ()>,
    listed: u64,
    kept: List<DocumentFile>,
    total: u32,
}

impl State {
    pub(crate) fn new(tasks: u32) -> Self {
        Self {
            rows: Map::with_capacity(tasks),
            unsaved: Set::with_capacity(tasks),
            pending: Map::with_capacity(tasks),
            flight: None,
        }
    }

    pub(crate) fn raise(&mut self, tasks: u32) {
        self.rows.raise(tasks);
        self.unsaved.raise(tasks);
        self.pending.raise(tasks);
    }

    fn clear(&mut self, goal: u64) {
        self.pending.remove(&goal);
        self.unsaved.remove(&goal);
        if let Some((_, reading)) = self.flight
            && reading == goal
        {
            self.flight = None;
        }
    }

    pub(crate) fn restore(&mut self, row: KeptDocuments) {
        self.clear(row.work);
        if row.state == KeptState::Reading {
            self.pending.insert(row.work, Pending::new()).expect("one read per goal");
        }
        self.rows.insert(row.work, row).expect("one plan per goal");
    }
}

impl Pending {
    fn new() -> Self {
        Self { files: None, wait: None, backoff: None }
    }

    fn ask(&self, head: Commit, root: &[u8], budget: u32) -> Read {
        match &self.files {
            None => Read::File { head, path: bytes::copy_of(root), max_bytes: budget },
            // At the total bound still allow an empty file; the forge needs a nonzero cap.
            Some(files) => Read::File {
                head,
                path: path(root, files.name()),
                max_bytes: budget
                    .min(GOAL_PLAN_FILE_BYTES)
                    .min(GOAL_PLAN_TOTAL_BYTES.saturating_sub(files.total).max(1)),
            },
        }
    }
}

impl Files {
    fn new(entries: Box<[Entry]>) -> Self {
        let count = u32::try_from(entries.len()).expect("bounded directory answer");
        let mut names = Map::with_capacity(count);
        for entry in entries {
            if entry.kind == EntryKind::File
                && entry.name.len() <= usize_of(GOAL_PLAN_NAME_BYTES)
                && entry.name.ends_with(b".md")
                && !entry.name.contains(&b'/')
            {
                names.insert(entry.name, ()).expect("at most one name per entry");
            }
        }
        Self { names, listed: u64::from(count), kept: List::with_capacity(GOAL_PLAN_FILES), total: 0 }
    }

    fn name(&self) -> &[u8] {
        self.names.first().expect("a wanted file").0
    }

    fn done(&self) -> bool {
        self.names.is_empty() || self.kept.room() == 0
    }
}

/// Record the intent in this forge decision. Its output drain saves `Reading`
/// before `resume` can send the first read.
pub fn keep(d: &mut Domain, goal: u64, repository: Repository, commit: Commit) {
    d.goal_plans.restore(KeptDocuments { work: goal, repository, commit, state: KeptState::Reading });
    d.goal_plans.unsaved.insert(goal).expect("one new plan per goal");
}

pub(crate) fn save_requested(d: &mut Domain, out: &mut Queue<Request>) {
    if d.goal_plans.unsaved.is_empty() {
        return;
    }
    for _ in 0..d.goal_plans.unsaved.len() {
        let goal = *d.goal_plans.unsaved.iter().next().expect("counted new plans");
        d.goal_plans.unsaved.remove(&goal);
        save(d.goal_plans.rows.get(&goal).expect("new plan"), out);
    }
}

pub(crate) fn landed(d: &mut Domain, row: &ChangeRow) {
    let Some(source) = &row.source else { return };
    let Some(commit) = row.source_head else { return };
    let Some(hold) = d.hold(&crate::branch_name(row.repository, source)) else { return };
    if row.goal == Some(hold.task) && hold.dot_goal == crate::DotGoal::Goal {
        keep(d, hold.task, row.repository, commit);
    }
}

/// A release does not wait for the reading. The locked-in commit, not the
/// live ref, is used for each read and for resuming the reading at restart.
pub(crate) fn releasing(d: &mut Domain, work: u64) {
    if d.goal_plans.rows.contains_key(&work) {
        return;
    }
    let Some(documents) = d.documents(work) else { return };
    let Some(commit) = documents.head else { return };
    keep(d, work, documents.repository, commit);
}

fn root(d: &Domain, work: u64, repository: Repository) -> &'static [u8] {
    if let Some(documents) = d.documents(work)
        && documents.repository == repository
    {
        b""
    } else {
        ROOT
    }
}

fn path(root: &[u8], name: &[u8]) -> Box<[u8]> {
    if root.is_empty() { bytes::copy_of(name) } else { bytes::concat(&[root, b"/", name]) }
}

impl Domain {
    /// The plan recorded for this goal, including a read that has not finished.
    #[must_use]
    pub fn goal_plan(&self, goal: u64) -> Option<&KeptDocuments> {
        self.goal_plans.rows.get(&goal)
    }
}

fn save(row: &KeptDocuments, out: &mut Queue<Request>) {
    out.push(Request::Save { record: Stored::KeptDocuments(row.clone()), read_afresh: None, release: None });
}

pub(crate) fn erase(d: &mut Domain, goal: u64, out: &mut Queue<Request>) -> bool {
    d.goal_plans.clear(goal);
    if d.goal_plans.rows.remove(&goal).is_some() {
        out.push(Request::Erase { key: Key::KeptDocuments { work: goal } });
        true
    } else {
        false
    }
}

pub(crate) fn erase_repository(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    let mut goals = List::with_capacity(d.goal_plans.rows.len());
    for (goal, row) in &d.goal_plans.rows {
        if row.repository == repository {
            goals.push(*goal).expect("one plan per goal");
        }
    }
    for goal in goals.into_boxed() {
        erase(d, goal, out);
    }
}

fn next(d: &Domain) -> Option<u64> {
    if d.goal_plans.pending.is_empty()
        || d.goal_plans.flight.is_some()
        || !d.fresh_reads_in()
        || !d.room_for_revision_read()
    {
        return None;
    }
    for (goal, pending) in &d.goal_plans.pending {
        if pending.wait.is_none() && !d.goal_plans.unsaved.contains(goal) {
            return Some(*goal);
        }
    }
    None
}

pub(crate) fn ready(d: &Domain) -> bool {
    next(d).is_some()
}

pub(crate) fn resume(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(goal) = next(d) else { return };
    let row = d.goal_plans.rows.get(&goal).expect("read has a plan");
    let repository = row.repository;
    let pending = d.goal_plans.pending.get(&goal).expect("scheduled read");
    let read = pending.ask(row.commit, root(d, goal, repository), env.limits.client.answer_bytes);
    let sequence = d.sequence.checked_add(1).expect("forge read sequence");
    assert!(sequence < 1_u64 << 60_u32, "forge read token space");
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 60_u32));
    d.goal_plans.flight = Some((owner, goal));
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn reading(d: &Domain, owner: Token) -> bool {
    if let Some((reading, _)) = d.goal_plans.flight { reading == owner } else { false }
}

pub(crate) fn answered(d: &mut Domain, env: &Env<Limits>, result: Result<Answer, Error>, out: &mut Queue<Request>) {
    let (_, goal) = d.goal_plans.flight.take().expect("the answer owns the read");
    if d.stopping {
        return;
    }
    let repository = d.goal_plans.rows.get(&goal).expect("read has a plan").repository;
    let root = root(d, goal, repository);
    let row = d.goal_plans.rows.get_mut(&goal).expect("read has a plan");
    let pending = d.goal_plans.pending.get_mut(&goal).expect("read is pending");
    if !take(pending, row.commit, root, result) {
        let limit = env.limits.client.poll_max;
        let delay = match pending.backoff {
            Some(previous) => previous.saturating_mul(2),
            None => env.limits.client.backoff,
        }
        .min(limit);
        pending.backoff = Some(delay);
        pending.wait = Some(env.now.saturating_add(delay));
        return;
    }
    pending.backoff = None;
    if let Some(files) = &pending.files
        && files.done()
    {
        let files = pending.files.take().expect("read ended");
        let left = files.listed.saturating_sub(u64::from(files.kept.len()));
        row.state = KeptState::Kept { files: files.kept.into_boxed(), left };
        save(row, out);
        d.goal_plans.pending.remove(&goal);
    }
}

fn take(pending: &mut Pending, commit: Commit, root: &[u8], result: Result<Answer, Error>) -> bool {
    let Some(files) = &mut pending.files else {
        let entries = match result {
            Ok(Answer::Directory { head, path, entries, truncated: false })
                if head == commit && path.as_ref() == root =>
            {
                entries
            }
            // No directory at this path, including a tree with a file there.
            Err(Error::Missing) if !root.is_empty() => Box::new([]),
            Ok(Answer::File { head, path, .. }) if !root.is_empty() && head == commit && path.as_ref() == root => {
                Box::new([])
            }
            // A cut listing cannot tell us how many names were left out.
            Ok(_) | Err(_) => return false,
        };
        pending.files = Some(Files::new(entries));
        return true;
    };
    let Ok(Answer::File { head, path: answered, bytes, truncated }) = result else { return false };
    if head != commit || answered != path(root, files.name()) {
        return false;
    }
    let name = files.names.first().expect("requested name").0.clone();
    files.names.remove(&name);
    let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let total = files.total.saturating_add(length);
    if !truncated && length <= GOAL_PLAN_FILE_BYTES && total <= GOAL_PLAN_TOTAL_BYTES {
        files.total = total;
        files.kept.push(DocumentFile { name, bytes }).expect("asked with file room");
    }
    true
}

pub(crate) fn fire(d: &mut Domain, now: Time) {
    if d.goal_plans.pending.is_empty() {
        return;
    }
    let mut due = List::with_capacity(d.goal_plans.pending.len());
    for (goal, pending) in &d.goal_plans.pending {
        if let Some(at) = pending.wait
            && at <= now
        {
            due.push(*goal).expect("one retry per goal");
        }
    }
    for goal in due.into_boxed() {
        d.goal_plans.pending.get_mut(&goal).expect("a due retry").wait = None;
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Time> {
    if d.goal_plans.pending.is_empty() {
        return None;
    }
    let mut next: Option<Time> = None;
    for (_, pending) in &d.goal_plans.pending {
        if let Some(at) = pending.wait {
            next = Some(match next {
                Some(before) => before.min(at),
                None => at,
            });
        }
    }
    next
}
