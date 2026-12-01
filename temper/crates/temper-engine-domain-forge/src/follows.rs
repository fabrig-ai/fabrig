//! Hearing source landings (temper/docs/design/domain/forge/follows.md, 3, 7 and 9).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::waits::{self, follow};
use crate::{Domain, Key, Limits, Name, Request, Stored};
use alloc::boxed::Box;
use skein_forge::api::{self, Commit, Repository};
use skein_lib::{Env, List, Queue, Time, Token};
pub use temper_engine_domain_forge_vocabulary::follows::*;
#[expect(hidden_glob_reexports, reason = "the top keeps its private namesake module")]
mod acts;
pub use acts::FollowAct;
pub(crate) use acts::asked;

#[derive(Hash, Debug)]
pub(crate) enum Pending {
    Tip { key: (u32, u32) },
    Range(Range),
}
impl Pending {
    const fn key(&self) -> (u32, u32) {
        match self {
            Self::Tip { key } => *key,
            Self::Range(range) => range.key,
        }
    }
}
/// The same source read drives admission, reporting, and expiry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum ReadWait {
    Fresh,
    Tip,
    Range { before: Commit, after: Commit },
}

#[derive(Hash, Debug)]
pub(crate) struct Range {
    key: (u32, u32),
    before: Commit,
    after: Commit,
    files: Option<Box<[Box<[u8]>]>>,
    commits: List<FollowCommit>,
    more_commits: u32,
    page: u32,
}
impl Domain {
    pub fn follow_start(&self, project: u32, follow: u32, after: Commit) -> Result<FollowRow, FollowRefusal> {
        let mut row = self.follow_row(project, follow).cloned().ok_or(FollowRefusal::UnknownFollow)?;
        if row.stopped.is_some() {
            return Err(FollowRefusal::Stopped);
        }
        let mut found = false;
        for entry in &mut row.queue {
            if entry.after != after {
                continue;
            }
            found = true;
            match &entry.state {
                FollowState::Ended(_) => {
                    entry.remake = true;
                    entry.word = true;
                }
                FollowState::NotMade
                | FollowState::WaitsWord
                | FollowState::WaitsFor(_)
                | FollowState::HeldByOwner(_) => {
                    entry.word = true;
                    entry.state = FollowState::NotMade;
                }
                FollowState::Producing | FollowState::Held(_) => return Err(FollowRefusal::AlreadyStarted),
            }
        }
        if found {
            return Ok(row);
        }
        for skip in &row.skips {
            if skip.after == after {
                return Err(FollowRefusal::Skipped);
            }
        }
        Err(FollowRefusal::UnknownEntry)
    }
    #[must_use]
    pub fn follow_task(&self, task: u64) -> Option<&FollowRow> {
        let mut found = None;
        for (_, row) in &self.follow_rows {
            if row.task == Some(task) {
                found = Some(row);
                break;
            }
        }
        found
    }
    #[must_use]
    pub fn follow_row(&self, project: u32, follow: u32) -> Option<&FollowRow> {
        self.follow_rows.get(&(project, follow))
    }
    /// Follow records in (project, follow number) order.
    pub fn follow_rows(&self) -> impl Iterator<Item = (&(u32, u32), &FollowRow)> {
        self.follow_rows.iter()
    }

    #[must_use]
    pub fn follow_lag(&self, project: u32, follow: u32) -> FollowLag {
        let entries = match self.follow_row(project, follow) {
            Some(row) => row.queue.clone(),
            None => Box::new([]),
        };
        FollowLag { count: u32::try_from(entries.len()).expect("bounded follow queue"), entries }
    }
}
pub(crate) fn register(d: &mut Domain, env: &Env<Limits>, row: FollowRow, out: &mut Queue<Request>) {
    let key = (row.project, row.follow);
    let Some(prior) = d.follow_rows.get(&key) else { return };
    if prior == &row {
        return;
    }
    let had_end = has_ended(prior);
    if let Some(old) = prior.task
        && (row.task != Some(old) || row.stopped.is_some())
    {
        waits::forget(d, old);
    }
    if let Some(task) = row.task
        && row.stopped.is_none()
    {
        follow::kept(d, task, &row, env.wall);
    }
    for entry in &row.queue {
        if let Some(change) = entry.change {
            out.push(Request::WakeProcedure { task: change });
        }
    }
    save(&row, had_end, out);
    d.follow_rows.insert(key, row).expect("existing follow");
}
fn has_ended(row: &FollowRow) -> bool {
    for entry in &row.queue {
        if let FollowState::Ended(_) = entry.state {
            return true;
        }
    }
    false
}

fn mark(project: u32, approvals: bool, out: &mut Queue<Request>) {
    let follow = crate::follows_subject(project);
    let tasks: Box<[u64]> = if approvals { Box::new([follow, crate::APPROVALS_SUBJECT]) } else { Box::new([follow]) };
    out.push(Request::Marked { tasks });
}

fn save(row: &FollowRow, had_end: bool, out: &mut Queue<Request>) {
    if let Some(task) = row.task {
        out.push(Request::WakeProcedure { task });
    }
    out.push(Request::Save { read_afresh: None, release: None, record: Stored::Follow(row.clone()) });
    mark(row.project, had_end || has_ended(row), out);
}
/// Remove followed entries; resume admits the next range once there is room.
pub fn followed(d: &mut Domain, project: u32, follow: u32, afters: &[Commit], out: &mut Queue<Request>) {
    let Some(row) = d.follow_rows.get_mut(&(project, follow)) else { return };
    let had_end = has_ended(row);
    let mut queue = List::with_capacity(u32::try_from(row.queue.len()).expect("bounded queue"));
    for entry in &row.queue {
        if !afters.contains(&entry.after) {
            queue.push(entry.clone()).expect("remaining queue");
        }
    }
    row.queue = queue.into_boxed();
    if let Some(task) = row.task
        && row.stopped.is_none()
    {
        d.wait_reports.changed(task);
    }
    save(row, had_end, out);
}
pub(crate) fn keep(
    d: &mut Domain,
    project: u32,
    follow: u32,
    before: Option<crate::settings::FollowOwner>,
    out: &mut Queue<Request>,
) {
    let key = (project, follow);
    if let Some(setting) = d.follow(project, follow).cloned() {
        let mut retired = None;
        if let Some(row) = d.follow_rows.get_mut(&key) {
            let changed = match (before, setting.owner) {
                (Some(crate::settings::FollowOwner::Person(_)), crate::settings::FollowOwner::Person(_))
                | (None, crate::settings::FollowOwner::Person(_) | crate::settings::FollowOwner::Task(_)) => false,
                (Some(owner), next) => owner != next,
            };
            if changed {
                if let Some(task) = row.task.take() {
                    retired = Some(task);
                    out.push(Request::CancelFollow { project, task, reason: b"its owner changed".as_slice().into() });
                }
                remaking(row);
            }
            if row.stopped.take().is_some() {
                retired = retired.or(row.task.take());
                remaking(row);
            }
            if let Some(task) = row.task {
                d.wait_reports.changed(task);
            }
            save(row, false, out);
        } else {
            let row = FollowRow {
                project,
                follow,
                source: Repository {
                    forge: setting.source.repository.forge,
                    repository: setting.source.repository.repository,
                },
                branch: setting.source.branch.clone(),
                heard: None,
                task: None,
                stopped: None,
                queue: Box::new([]),
                skips: Box::new([]),
                parity: None,
                questions: Box::new([]),
                pending: None,
            };
            save(&row, false, out);
            d.follow_rows.insert(key, row).expect("accepted follow bound");
        }
        if let Some(task) = retired {
            waits::forget(d, task);
        }
    } else if let Some(row) = d.follow_rows.remove(&key) {
        if let Some(task) = row.task {
            waits::forget(d, task);
            out.push(Request::CancelFollow { project, task, reason: b"the follow was removed".as_slice().into() });
        }
        forget_reads(d, key);
        out.push(Request::Erase { key: Key::Follow { project, follow } });
        mark(project, has_ended(&row), out);
    }
    if let Some(row) = d.follow_rows.get(&key)
        && row.task.is_none()
        && row.stopped.is_none()
        && branch_ready(d, row)
    {
        out.push(Request::FollowRun { project, follow });
    }
    d.tier_ops.dirty = true;
}
pub(crate) fn wake_owed_notices(d: &Domain, out: &mut Queue<Request>) {
    for (_, row) in &d.follow_rows {
        if let Some(task) = row.task
            && row.stopped.is_none()
        {
            for entry in &row.queue {
                if entry.notice_owed {
                    out.push(Request::WakeProcedure { task });
                    break;
                }
            }
        }
    }
}

pub(crate) fn forget_reads(d: &mut Domain, key: (u32, u32)) {
    d.follow_retry.remove(&key);
    // At most one read of a follow is in flight.
    if let Some(owner) = read_owner(d, key) {
        d.follow_reads.remove(&owner);
        crate::domain::outage::forget_read(d, owner);
    }
}

fn read_owner(d: &Domain, key: (u32, u32)) -> Option<Token> {
    for (owner, pending) in &d.follow_reads {
        if pending.key() == key {
            return Some(*owner);
        }
    }
    None
}

pub(crate) fn branch<'a>(d: &'a Domain, row: &'a FollowRow) -> Option<&'a [u8]> {
    let repository = d.repository(row.source);
    let branch = if row.branch.is_empty() { &repository?.landing } else { &row.branch };
    if let Some(row) = repository
        && crate::routing::copy_ref(&row.prefix, branch).is_some()
    {
        None
    } else {
        Some(branch)
    }
}
pub(crate) fn watches(d: &Domain, names: &mut List<Name>) {
    for (_, row) in &d.follow_rows {
        if d.repositories.contains_key(&row.source)
            && !d.forge_ended(row.source.forge)
            && let Some(branch) = branch(d, row)
        {
            let name = crate::tiers::name(row.source, branch);
            if !names.as_slice().contains(&name) {
                names.push(name).expect("one watch per follow");
            }
        }
    }
}
pub(crate) fn observed(d: &mut Domain, repository: Repository, branch: &[u8], after: Commit, out: &mut Queue<Request>) {
    let mut keys = List::with_capacity(d.follow_rows.capacity());
    for (key, row) in &d.follow_rows {
        if row.source == repository && self::branch(d, row) == Some(branch) {
            keys.push(*key).expect("follow keys");
        }
    }
    let source = !keys.is_empty();
    let name = crate::tiers::name(repository, branch);
    let first = !crate::domain::branch_observed(d, &name);
    if source && !crate::domain::fresh_reads_in(d) {
        d.fresh_branches.insert(name).expect("follow sources fit watches");
    }
    for key in keys.into_boxed() {
        d.follow_retry.remove(&key);
        let task = d.follow_rows.get(&key).expect("collected follow").task;
        let stalled = match task {
            Some(task) => follow::source_stalled(d, task),
            None => false,
        };
        let row = d.follow_rows.get_mut(&key).expect("collected follow");
        if let Some(task) = task
            && row.stopped.is_none()
        {
            d.wait_reports.changed(task);
        }
        if first {
            wake(row, out);
        }
        if row.heard.is_none() && !stalled {
            row.heard = Some(after);
            save(row, false, out);
        }
    }
    if source {
        let name = crate::tiers::name(repository, branch);
        if let Some(head) = d.heads.get_mut(&name)
            && head.commit != after
        {
            head.commit = after;
            out.push(Request::Save { read_afresh: None, release: None, record: Stored::BranchHead(head.clone()) });
        }
    }
}
pub(crate) fn branch_ready(d: &Domain, row: &FollowRow) -> bool {
    let Some(branch) = branch(d, row) else { return false };
    crate::domain::branch_read(d, &crate::tiers::name(row.source, branch))
}
fn wake(row: &FollowRow, out: &mut Queue<Request>) {
    if row.stopped.is_some() {
        return;
    }
    match row.task {
        Some(_) => {}
        None => out.push(Request::FollowRun { project: row.project, follow: row.follow }),
    }
}
pub(crate) fn fresh(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    for (_, row) in &d.follow_rows {
        if row.source != repository {
            continue;
        }
        let Some(branch) = branch(d, row) else { continue };
        if !d.fresh_branches.contains(&crate::tiers::name(row.source, branch)) {
            if let Some(task) = row.task
                && row.stopped.is_none()
            {
                d.wait_reports.changed(task);
            }
            wake(row, out);
        }
    }
}
fn tip(d: &Domain, row: &FollowRow) -> Option<Commit> {
    Some(d.heads.get(&crate::tiers::name(row.source, branch(d, row)?))?.commit)
}
pub(crate) fn read_wait(d: &Domain, row: &FollowRow, fresh_tip: bool) -> Option<ReadWait> {
    if d.forge_ended(row.source.forge) || !d.repositories.contains_key(&row.source) || branch(d, row).is_none() {
        return None;
    }
    if let Some(owner) = read_owner(d, (row.project, row.follow)) {
        return match d.follow_reads.get(&owner).expect("the follow's pending read") {
            Pending::Tip { .. } => Some(ReadWait::Tip),
            Pending::Range(range) => Some(ReadWait::Range { before: range.before, after: range.after }),
        };
    }
    if row.queue.len() >= skein_lib::usize_of(d.follow_queue) {
        return None;
    }
    if fresh_tip || row.heard.is_none() {
        return Some(ReadWait::Tip);
    }
    if !branch_ready(d, row) {
        return Some(ReadWait::Fresh);
    }
    let before = row.heard?;
    let after = tip(d, row)?;
    if before == after { None } else { Some(ReadWait::Range { before, after }) }
}

fn next(d: &Domain) -> Option<((u32, u32), ReadWait)> {
    for (key, row) in &d.follow_rows {
        if let Some(task) = row.task
            && follow::source_stalled(d, task)
        {
            continue;
        }
        if read_owner(d, *key).is_some() || d.follow_retry.contains_key(key) {
            continue;
        }
        if let Some(read @ (ReadWait::Tip | ReadWait::Range { .. })) = read_wait(d, row, follow::fresh_tip(d, row.task))
        {
            return Some((*key, read));
        }
    }
    None
}
pub(crate) fn waiting(d: &Domain) -> bool {
    next(d).is_some()
}
pub(crate) fn resume(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let next = next(d);
    let Some((key, reading)) = next else { return };
    let row = d.follow_rows.get(&key).expect("collected follow");
    let repository = row.source;
    d.sequence = d.sequence.checked_add(1).expect("follow read sequence");
    let owner = Token::new(d.sequence | (1_u64 << 63));
    let (pending, read) = match reading {
        ReadWait::Tip => (
            Pending::Tip { key },
            api::Read::Branch { branch: Box::from(branch(d, row).expect("adopted source branch")) },
        ),
        ReadWait::Range { before, after } => (
            Pending::Range(Range {
                key,
                before,
                after,
                files: None,
                commits: List::with_capacity(env.limits.follow_commits),
                more_commits: 0,
                page: 0,
            }),
            api::Read::Compare { before, after },
        ),
        ReadWait::Fresh => unreachable!("waiting on the shared fresh reads"),
    };
    if let Some(task) = row.task
        && row.stopped.is_none()
    {
        follow::reading(d, task, reading, env.wall);
    }
    d.follow_reads.insert(owner, pending).expect("one read per follow");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}
pub(crate) fn refused(d: &mut Domain, owner: Token, error: api::Error) {
    if let Some(pending) = d.follow_reads.get(&owner)
        && let Some(row) = d.follow_rows.get(&pending.key())
        && let Some(task) = row.task
    {
        follow::refused(d, task, error);
    }
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let Some(read) = d.follow_reads.remove(&owner) else { return };
    let Some(row) = d.follow_rows.get(&read.key()) else { return };
    let task = if row.stopped.is_none() { row.task } else { None };
    if let Some(task) = task {
        d.wait_reports.changed(task);
    }
    if !d.repositories.contains_key(&row.source) {
        return;
    }
    let mut pending = match read {
        Pending::Range(range) => range,
        Pending::Tip { key } => {
            answer_tip(d, env, key, result, out);
            return;
        }
    };
    if pending.page == 0 {
        pending.files = match result {
            Ok(api::Answer::Compare { before, after, files, changed, .. })
                if before == pending.before && after == pending.after && skein_lib::len_u64(files.len()) == changed =>
            {
                if let Some(task) = task {
                    follow::advanced(d, task, env.wall);
                }
                Some(files)
            }
            Ok(_) => {
                if let Some(task) = task {
                    follow::refused(d, task, api::Error::InvalidAnswer);
                }
                None
            }
            Err(_) => None,
        };
        pending.page = 1;
        ask_commits(d, env, owner, pending, out);
        return;
    }
    match result {
        Ok(api::Answer::Commits { commits, more }) if !commits.is_empty() || !more => {
            for commit in commits {
                if pending.commits.len() == env.limits.follow_commits {
                    let mut newest = List::with_capacity(env.limits.follow_commits);
                    for commit in pending.commits.as_slice().get(1..).expect("full commits") {
                        newest.push(commit.clone()).expect("retained newest");
                    }
                    pending.commits = newest;
                    pending.more_commits = pending.more_commits.saturating_add(1);
                }
                let end = commit.message.len().min(skein_lib::usize_of(env.limits.follow_message_bytes));
                pending
                    .commits
                    .push(FollowCommit {
                        id: commit.id,
                        message: Box::from(commit.message.get(..end).expect("message prefix")),
                    })
                    .expect("newest commits");
            }
            if more && let Some(page) = pending.page.checked_add(1) {
                if let Some(task) = task {
                    follow::advanced(d, task, env.wall);
                }
                pending.page = page;
                ask_commits(d, env, owner, pending, out);
                return;
            }
            if more {
                pending.files = None;
            }
        }
        Ok(_) | Err(_) => pending.files = None,
    }
    finish_range(d, env, pending, out);
}
fn answer_tip(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (u32, u32),
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.follow_rows.get(&key) else { return };
    let task = row.task;
    let forced = follow::fresh_tip(d, task);
    if row.heard.is_some() && !forced {
        return;
    }
    if let Ok(api::Answer::Commit(after)) = result {
        let repository = row.source;
        let Some(branch) = branch(d, row) else { return };
        let branch = Box::from(branch);
        if forced {
            // This own read can be the first since a restart, before the watch supplies a head.
            let name = crate::tiers::name(repository, &branch);
            if !d.heads.contains_key(&name)
                && !crate::domain::heads::record(
                    d,
                    env,
                    crate::BranchHead { name, commit: after, owned: false },
                    None,
                    out,
                )
            {
                retry_tip(d, env, key);
                return;
            }
        }
        if let Some(task) = task {
            follow::tip_observed(d, task);
        }
        observed(d, repository, &branch, after, out);
    } else {
        if let Some(task) = task
            && result.is_ok()
        {
            follow::refused(d, task, api::Error::InvalidAnswer);
        }
        retry_tip(d, env, key);
    }
}

fn retry_tip(d: &mut Domain, env: &Env<Limits>, key: (u32, u32)) {
    d.follow_retry.insert(key, env.now.saturating_add(env.limits.client.backoff)).expect("one retry per follow");
}

fn ask_commits(d: &mut Domain, env: &Env<Limits>, owner: Token, pending: Range, out: &mut Queue<Request>) {
    let repository = d.follow_rows.get(&pending.key).expect("read's follow").source;
    let read = api::Read::Commits { before: pending.before, after: pending.after, page: pending.page };
    d.follow_reads.insert(owner, Pending::Range(pending)).expect("replaces follow read");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}
fn finish_range(d: &mut Domain, env: &Env<Limits>, pending: Range, out: &mut Queue<Request>) {
    let Some(row) = d.follow_rows.get(&pending.key) else { return };
    if !branch_ready(d, row) {
        return;
    }
    let Some(setting) = d.follow(pending.key.0, pending.key.1) else { return };
    let mut files = List::with_capacity(env.limits.follow_files);
    let mut more_files = 0_u32;
    let mut keep = setting.source.paths.is_empty() || pending.files.is_none();
    if let Some(known) = &pending.files {
        for file in known {
            if setting.source.paths.is_empty()
                || crate::domain::overlap(core::slice::from_ref(file), &setting.source.paths)
            {
                keep = true;
                if files.len() < env.limits.follow_files {
                    files.push(file.clone()).expect("bounded files");
                } else {
                    more_files = more_files.saturating_add(1);
                }
            }
        }
    }
    let mut pull = None;
    if let Some(task) = d.landed.get(&pending.after)
        && let Some(change) = d.changes.get(task)
        && change.repository == d.follow_rows.get(&pending.key).expect("read's follow").source
    {
        pull = change.pull;
    }
    let row = d.follow_rows.get_mut(&pending.key).expect("read's follow");
    if row.heard != Some(pending.before) {
        return;
    }
    let mut queued = false;
    for entry in &row.queue {
        if entry.after == pending.after {
            queued = true;
        }
    }
    if keep && !queued {
        let mut queue = List::with_capacity(env.limits.follow_queue);
        for entry in &row.queue {
            queue.push(entry.clone()).expect("existing queue");
        }
        queue
            .push(FollowEntry {
                before: pending.before,
                after: pending.after,
                pull,
                commits: pending.commits.into_boxed(),
                more_commits: pending.more_commits,
                files: match pending.files {
                    Some(_) => Some(files.into_boxed()),
                    None => None,
                },
                more_files,
                change: None,
                state: FollowState::NotMade,
                word: false,
                remake: false,
                notice_owed: false,
            })
            .expect("queue room reserved before read");
        row.queue = queue.into_boxed();
    }
    row.heard = Some(pending.after);
    save(row, false, out);
}
pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    let mut keys = List::with_capacity(d.follow_rows.capacity());
    for ((owner, follow), _) in &d.follow_rows {
        if *owner == project {
            keys.push(*follow).expect("project follows");
        }
    }
    for follow in keys.into_boxed() {
        keep(d, project, follow, None, out);
    }
}
pub(crate) fn deadline(d: &Domain) -> Option<Time> {
    let mut next: Option<Time> = None;
    for (_, due) in &d.follow_retry {
        next = Some(match next {
            Some(next) => next.min(*due),
            None => *due,
        });
    }
    next
}
pub(crate) fn fire(d: &mut Domain, now: Time) {
    let mut due = List::with_capacity(d.follow_retry.capacity());
    for (key, at) in &d.follow_retry {
        if *at <= now {
            due.push(*key).expect("baseline retries");
        }
    }
    for key in due.into_boxed() {
        d.follow_retry.remove(&key);
    }
}

pub(crate) fn release_repository(d: &mut Domain, repository: Repository) {
    for (_, row) in &d.follow_rows {
        if row.source == repository
            && row.stopped.is_none()
            && let Some(task) = row.task
        {
            d.wait_reports.changed(task);
        }
    }
    let mut keys = List::with_capacity(d.follow_reads.len());
    for (key, row) in &d.follow_reads {
        if match d.follow_rows.get(&row.key()) {
            Some(follow) => follow.source == repository,
            None => false,
        } {
            keys.push(*key).expect("bounded follow_reads");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.follow_reads.remove(&key).expect("collected follow_reads");
        crate::domain::outage::forget_read(d, key);
    }
    let mut keys = List::with_capacity(d.follow_retry.len());
    for (key, _row) in &d.follow_retry {
        if match d.follow_rows.get(key) {
            Some(follow) => follow.source == repository,
            None => false,
        } {
            keys.push(*key).expect("bounded follow_retry");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.follow_retry.remove(&key).expect("collected follow_retry");
    }
}
