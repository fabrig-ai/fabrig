//! A held goal branch is made across restarts and releases of a failed making.
//! Closing deletes it once a change landed it, and keeps it otherwise
//! (temper/docs/design/domain/forge/README.md, 2, and temper/docs/design/domain/forge/branches.md, 1, and temper/docs/design/domain/forge/effects.md, 2).
//! Copies share this taking machinery, with the base and pair ownership kept in
//! `copy_branch` (temper/docs/design/domain/copies/README.md, 2).
//! The root binds a recipe's parent branch; otherwise the adoption supplies the base
//! (temper/docs/design/domain/forge/branches.md, 1).
use super::copy_branch;
use super::read_line::{self, Waiter};
use super::{
    BranchHead, Domain, Env, Limits, LostReadState, Name, Request, Role, Stored, Writer, child, emit, keep_entry,
    save_hold, to_client,
};
use crate::DotGoal;
use alloc::boxed::Box;
use jig_domain_contract::{Up, procedures};
use skein_forge::api::{Answer, Commit, Error, Read, Write};
use skein_forge_client::{Condition, Effect, Entry, Outcome};
use skein_lib::{Duration, List, Queue, ReplyTo, Time, Token, Wall, bytes};

#[derive(Hash, Debug)]
pub(crate) struct Making {
    pub(crate) task: u64,
    pub(crate) name: Name,
    entry: Option<u64>,
    read: MakingRead,
    pub(crate) state: LostReadState,
    retry_at: Option<Time>,
    since: Wall,
    last_answer: Option<Error>,
    backoff: Duration,
    pub(crate) outbox_wait: Option<RoomWait>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum MakingRead {
    Branch,
    Base,
    Source,
}

/// Outbox room waits reserve no number; fresh numbers follow wait order
/// (temper/docs/design/domain/forge/branches.md, 1).
#[derive(Hash, Debug)]
pub(crate) struct RoomWait {
    pub(crate) order: u64,
    pub(crate) since: Wall,
}

impl Domain {
    /// Managed goal holds whose bases the root can rebind on restore.
    #[must_use]
    pub fn goal_branch_holds(&self) -> Box<[(Name, u64)]> {
        let mut holds = List::with_capacity(self.holds.len());
        for (name, hold) in &self.holds {
            if is_goal(self, name) {
                holds.push((name.clone(), hold.task)).expect("bounded by holds");
            }
        }
        holds.into_boxed()
    }

    #[must_use]
    pub fn is_goal_branch(&self, name: &Name) -> bool {
        is_goal(self, name)
    }

    /// Rebuildable from the task's work and the parent's hold; not a store row.
    pub fn bind_goal_base(&mut self, name: Name, base: crate::GoalBase) {
        assert!(self.holds.contains_key(&name) && is_goal(self, &name), "a recipe base belongs to a goal hold");
        self.goal_bases.insert(name, base).expect("one base per held branch");
    }

    /// Read the base of a close change's destination, which is the goal's branch.
    #[must_use]
    pub fn close_base(
        &self,
        repository: skein_forge::api::Repository,
        branch: &[u8],
        limits: &Limits,
    ) -> Option<Box<[u8]>> {
        let goal = if self.goal_bases.is_empty() {
            None
        } else {
            let what = crate::routing::branch_what(branch, limits.name_bytes)?;
            self.goal_bases.get(&Name { forge: repository.forge, repository: repository.repository, what })
        };
        base_branch(self, repository, goal)
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_making_read_waiters(&self) -> Box<[u64]> {
        let mut tasks = List::with_capacity(self.makings.len());
        for (_, pending) in &self.makings {
            if pending.state == LostReadState::WaitingForRoom && pending.retry_at.is_none() {
                tasks.push(pending.task).expect("counted making readers");
            }
        }
        tasks.into_boxed()
    }
}

/// A taking retains its outbox number through branch reads and read retries,
/// but gives it up while waiting for outbox room (domain/forge/branches.md, 1).
pub(super) fn reserved_before(d: &Domain, number: u64) -> bool {
    for (_, pending) in &d.makings {
        if let Some(entry) = pending.entry
            && entry < number
        {
            return true;
        }
    }
    false
}

pub(super) fn is_goal(d: &Domain, name: &Name) -> bool {
    let provider = skein_forge::api::Repository { forge: name.forge, repository: name.repository };
    match d.repositories.get(&provider) {
        Some(repository) => crate::items::goal_branch(name, &repository.prefix).is_some(),
        None => false,
    }
}

fn managed(d: &Domain, name: &Name) -> bool {
    is_goal(d, name) || copy_branch::is_copy(d, name)
}

pub(super) fn landed(d: &Domain, name: &Name) -> bool {
    let Some(tip) = d.branch_head(name) else { return false };
    for (_, row) in &d.changes {
        if row.repository.forge == name.forge
            && row.repository.repository == name.repository
            && super::landed_commit(&row.change.state).is_some()
            && match &row.source {
                Some(source) => crate::items::branch_matches(name, source) && row.source_head == Some(tip),
                None => crate::items::branch_matches(name, &row.branch) && row.result.head == Some(tip),
            }
        {
            return true;
        }
    }
    false
}

pub(super) fn waiting(d: &Domain, name: &Name) -> bool {
    if reading(d, name) {
        return true;
    }
    for (_, row) in &d.entries {
        if makes(&row.entry, name) {
            return true;
        }
    }
    false
}

fn makes(entry: &Entry, name: &Name) -> bool {
    if entry.repository.forge != name.forge || entry.repository.repository != name.repository {
        return false;
    }
    match &entry.effect.write {
        Write::CreateBranch { branch, .. } => crate::items::branch_matches(name, branch),
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::Status { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::DeleteBranch { .. } => false,
    }
}

pub(super) fn reading(d: &Domain, name: &Name) -> bool {
    for (_, pending) in &d.makings {
        if &pending.name == name {
            return true;
        }
    }
    false
}

/// A making belongs to the fresh reads only while its read is out
/// (temper/docs/design/domain/forge/branches.md, 1).
pub(crate) fn read_out(pending: &Making) -> bool {
    pending.state == LostReadState::Asked && pending.retry_at.is_none() && pending.outbox_wait.is_none()
}

pub(super) fn reading_afresh(d: &Domain) -> bool {
    for (_, pending) in &d.makings {
        if read_out(pending) {
            return true;
        }
    }
    false
}

pub(super) fn base_wait(d: &Domain, repository: skein_forge::api::Repository, base: &[u8]) -> bool {
    for (name, _) in &d.holds {
        if name.forge == repository.forge
            && name.repository == repository.repository
            && crate::items::branch_matches(name, base)
            && is_goal(d, name)
            && (!super::repository_fresh(d, repository) || waiting(d, name))
        {
            return true;
        }
    }
    false
}

/// A released drift is read before the goal can write design again (domain/forge/branches.md, 3).
pub(super) fn accept_release(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    let mut names = List::with_capacity(env.limits.holds);
    for (name, hold) in &d.holds {
        if hold.task == task && hold.drift.is_some() && is_goal(d, name) {
            names.push(name.clone()).expect("goal branches bounded by holds");
        }
    }
    for name in &names {
        let hold = d.holds.get_mut(name).expect("collected goal hold");
        hold.drift = None;
        save_hold(out, hold.clone());
        start(d, env, name.clone(), None, out);
    }
}

pub(super) fn start(d: &mut Domain, env: &Env<Limits>, name: Name, entry: Option<u64>, out: &mut Queue<Request>) {
    start_at(d, env, name, entry, env.wall, out);
}

fn start_at(d: &mut Domain, env: &Env<Limits>, name: Name, entry: Option<u64>, since: Wall, out: &mut Queue<Request>) {
    if !managed(d, &name)
        || reading(d, &name)
        || (entry.is_some() && waiting(d, &name))
        || d.stopping
        || d.forge_ended(name.forge)
    {
        return;
    }
    let Some(hold) = d.holds.get(&name) else { return };
    let task = hold.task;
    if copy_branch::is_copy(d, &name) && !copy_branch::can_start(d, &name, task) {
        return;
    }
    let Some(resource) = to_client(&name, &env.limits) else { return };
    let branch = match resource.what {
        skein_forge_client::What::Branch(branch) => branch,
        skein_forge_client::What::Repository
        | skein_forge_client::What::Pull(_)
        | skein_forge_client::What::Issue(_) => return,
    };
    let Some(sequence) = d.sequence.checked_add(1) else {
        failed(task, name, b"goal branch read sequence exhausted", out);
        return;
    };
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 59));
    let pending = Making {
        task,
        name,
        entry,
        read: MakingRead::Branch,
        state: LostReadState::Asked,
        retry_at: None,
        since,
        last_answer: None,
        backoff: env.limits.client.backoff,
        outbox_wait: None,
    };
    if let Err((_, pending)) = d.makings.insert(owner, pending) {
        failed(pending.task, pending.name, b"goal branch read capacity exhausted", out);
        return;
    }
    child(
        d,
        env,
        skein_forge_client::Event::Read { owner, repository: resource.repository, read: Read::Branch { branch } },
        out,
    );
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let Some(pending) = d.makings.get(&owner) else { return };
    if d.stopping || !held(d, pending) {
        drop_making(d, owner);
        return;
    }
    let task = pending.task;
    if pending.read != MakingRead::Branch && parent_waiting(d, pending) {
        park_for_parent(d, env, owner, out);
        return;
    }
    let read_state = match result {
        Err(Error::Busy) => Some(LostReadState::WaitingForRoom),
        Err(Error::NotConnected) => Some(LostReadState::WaitingForConnection),
        Ok(_) | Err(_) => None,
    };
    if let Some(state) = read_state {
        let Some(pending) = d.makings.get_mut(&owner) else {
            unreachable!("making {owner:?} for task {task} keeps its row while waiting to read");
        };
        pending.last_answer = result.err();
        pending.state = state;
        if state == LostReadState::WaitingForRoom {
            read_line::join(d, Waiter::Making(owner), env.now, out);
        }
        return;
    }
    match pending.read {
        MakingRead::Base => {
            if let Ok(Answer::Commit(commit)) = result {
                let repository =
                    skein_forge::api::Repository { forge: pending.name.forge, repository: pending.name.repository };
                if !d.repositories.contains_key(&repository) {
                    drop_making(d, owner);
                    return;
                }
                make(d, env, owner, task, commit, out);
                return;
            }
        }
        MakingRead::Branch | MakingRead::Source => {}
    }
    if let Err(error @ (Error::Unavailable | Error::Timeout)) = result {
        retry(d, env, owner, error);
        return;
    }
    if pending.read == MakingRead::Source && keep_source(d, env, owner, task, &result, out) {
        return;
    }
    let mut pending = take_making(d, owner, task);
    pending.last_answer = result.as_ref().err().copied();
    pending.backoff = env.limits.client.backoff;
    read_result(d, env, owner, pending, result, out);
}

/// Keep the observation even when the creation must give up its outbox place.
fn keep_source(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    task: u64,
    result: &Result<Answer, Error>,
    out: &mut Queue<Request>,
) -> bool {
    let pending = d.makings.get(&owner).expect("source read has a making");
    let (project, branch, at) = match d.goal_bases.get(&pending.name) {
        Some(crate::GoalBase::Source { project, branch, at }) => (*project, branch, at),
        Some(crate::GoalBase::Parent(_) | crate::GoalBase::Offered(_) | crate::GoalBase::Refused(_)) | None => {
            // A recipe move changed the base while this read was in flight.
            read_base(d, env, owner, task, out);
            return true;
        }
    };
    let repository = skein_forge::api::Repository { forge: pending.name.forge, repository: pending.name.repository };
    let Some(repository) = d.repositories.get(&repository) else {
        drop_making(d, owner);
        return true;
    };
    let reason = match result {
        Ok(Answer::Commit(commit)) => {
            if let Some(at) = at
                && at != commit
            {
                bytes::concat(&[
                    branch,
                    b" is at ",
                    &crate::commit_text(commit),
                    b", not ",
                    &crate::commit_text(at),
                    b": push it and open again",
                ])
            } else {
                let hold = d.holds.get_mut(&pending.name).expect("source read belongs to its hold");
                hold.start_head = Some(*commit);
                save_hold(out, hold.clone());
                make(d, env, owner, task, *commit, out);
                return true;
            }
        }
        Err(Error::Missing) => bytes::concat(&[branch, b" is not in ", &repository.owner, b"/", &repository.name]),
        Ok(_) | Err(_) => return false,
    };
    let by = jig_domain_contract::ops::Party::Deployment { project };
    let pending = take_making(d, owner, task);
    emit(
        out,
        Request::Up(Up::Procedures(procedures::Up::Control {
            reply: ReplyTo::new(Token::new(task)),
            by,
            control: procedures::Control::Fail(procedures::Fail { task, reason }),
        })),
    );
    wake(d, &pending.name, out);
    released(d, task, out);
    true
}

fn retry(d: &mut Domain, env: &Env<Limits>, owner: Token, error: Error) {
    let pending = d.makings.get_mut(&owner).expect("making waiting to retry its read");
    pending.last_answer = Some(error);
    pending.state = LostReadState::WaitingForRetry;
    pending.retry_at = Some(env.now.saturating_add(pending.backoff));
    pending.backoff = pending.backoff.saturating_add(pending.backoff).min(env.limits.client.slow);
}

fn read_result(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: Making,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    if !d
        .repositories
        .contains_key(&skein_forge::api::Repository { forge: pending.name.forge, repository: pending.name.repository })
    {
        return;
    }
    match result {
        Ok(Answer::Commit(commit)) => {
            let copy = copy_branch::is_copy(d, &pending.name);
            if let Some(entry) = held_entry(d, &pending.name) {
                let expected = match entry.effect.write {
                    Write::CreateBranch { commit, .. } => commit,
                    Write::CreateIssue { .. }
                    | Write::OpenPull { .. }
                    | Write::Post { .. }
                    | Write::Review { .. }
                    | Write::Edit { .. }
                    | Write::SetReviewers { .. }
                    | Write::Close { .. }
                    | Write::Reopen { .. }
                    | Write::Merge { .. }
                    | Write::Update { .. }
                    | Write::Status { .. }
                    | Write::Dispatch { .. }
                    | Write::Rerun { .. }
                    | Write::DeleteBranch { .. } => unreachable!("held goal branch creation"),
                };
                let outcome = if expected == commit {
                    Outcome::Made { made: skein_forge_client::Made::Branch(commit), found: true }
                } else {
                    Outcome::Failed(Error::Exists)
                };
                d.client_out.push(skein_forge_client::Request::Outcome {
                    entry: entry.number,
                    task: entry.task,
                    outcome,
                });
                super::drain(d, env, out);
                return;
            }
            if let Some(crate::GoalBase::Source { .. }) = d.goal_bases.get(&pending.name)
                && kept_source(d, &pending.name) != Some(commit)
            {
                wake(d, &pending.name, out);
                failed(pending.task, pending.name, b"the held branch already exists at an unconfirmed commit", out);
                released(d, pending.task, out);
                return;
            }
            if copy {
                let confirmed = match d.copy(pending.task) {
                    Some(row) => row.base == commit,
                    None => false,
                };
                if !confirmed {
                    failed(pending.task, pending.name, b"the copy ref already exists at an unconfirmed commit", out);
                    released(d, pending.task, out);
                    return;
                }
            }
            let head = BranchHead { name: pending.name.clone(), commit, owned: true };
            let concerning = super::heads::concerning(d, &pending.name, Some(pending.task));
            if super::heads::record(d, env, head.clone(), concerning, out) {
                emit(out, Request::Save { read_afresh: None, release: None, record: Stored::BranchHead(head) });
            }
            super::writes::accept_head(d, &pending.name, commit, out);
            if !copy {
                emit(out, Request::CatchUpMade { name: pending.name.clone() });
            }
            wake(d, &pending.name, out);
            if copy {
                copy_branch::advance(d, env, pending.task, out);
            }
            released(d, pending.task, out);
        }
        Err(Error::Missing) if pending.read == MakingRead::Branch => missing(d, env, owner, pending, out),
        Err(error) => {
            wake(d, &pending.name, out);
            failed(pending.task, pending.name, &crate::effect_words::error_words(error), out);
            released(d, pending.task, out);
        }
        Ok(_) => {
            wake(d, &pending.name, out);
            failed(pending.task, pending.name, b"forge answered the branch read without a commit", out);
            released(d, pending.task, out);
        }
    }
}

/// Missing with no creation entry, a making joins the line and asks nothing
/// before the outbox settles (temper/docs/design/domain/forge/branches.md, 1).
fn missing(d: &mut Domain, env: &Env<Limits>, owner: Token, pending: Making, out: &mut Queue<Request>) {
    if let Some(entry) = held_entry(d, &pending.name) {
        super::resolve(d, env, entry.number, true, out);
        return;
    }
    if pending.entry.is_none() {
        if waiting(d, &pending.name) {
            return;
        }
        wait_for_room(d, env, owner, pending, out);
        return;
    }
    let task = pending.task;
    let inserted = d.makings.insert(owner, pending);
    assert!(inserted.is_ok(), "making {owner:?} of task {task} keeps its row for the base read");
    read_base(d, env, owner, task, out);
}

/// A child doesn't hold a reservation or a numbered entry while its parent makes its branch.
pub(crate) fn parent_waiting(d: &Domain, pending: &Making) -> bool {
    match d.goal_bases.get(&pending.name) {
        Some(crate::GoalBase::Parent(parent)) => waiting(d, parent),
        Some(crate::GoalBase::Offered(_) | crate::GoalBase::Source { .. } | crate::GoalBase::Refused(_)) | None => {
            false
        }
    }
}

fn park_for_parent(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let pending = expire_making(d, owner);
    wait_for_room(d, env, owner, pending, out);
}

fn read_base(d: &mut Domain, env: &Env<Limits>, owner: Token, task: u64, out: &mut Queue<Request>) {
    let Some(pending) = d.makings.get(&owner) else {
        unreachable!("making {owner:?} for task {task} keeps its row while starting its read");
    };
    if copy_branch::is_copy(d, &pending.name)
        && let Some(row) = d.copy(task)
    {
        make(d, env, owner, task, row.base, out);
        return;
    }
    match d.goal_bases.get(&pending.name) {
        Some(crate::GoalBase::Offered(commit)) => make(d, env, owner, task, *commit, out),
        Some(crate::GoalBase::Source { .. }) => match kept_source(d, &pending.name) {
            Some(commit) => make(d, env, owner, task, commit, out),
            None => start_read(d, env, owner, MakingRead::Source, out),
        },
        Some(crate::GoalBase::Refused(reason)) => {
            failed(task, pending.name.clone(), reason, out);
            let pending = take_making(d, owner, task);
            wake(d, &pending.name, out);
            released(d, task, out);
        }
        Some(crate::GoalBase::Parent(_)) | None => start_read(d, env, owner, MakingRead::Base, out),
    }
}

fn kept_source(d: &Domain, name: &Name) -> Option<Commit> {
    d.holds.get(name)?.start_head
}

fn start_read(d: &mut Domain, env: &Env<Limits>, owner: Token, read: MakingRead, out: &mut Queue<Request>) {
    let pending = d.makings.get_mut(&owner).expect("making starting its next read");
    pending.read = read;
    pending.since = env.wall;
    pending.last_answer = None;
    pending.backoff = env.limits.client.backoff;
    ask(d, env, owner, out);
}

fn make(d: &mut Domain, env: &Env<Limits>, owner: Token, task: u64, commit: Commit, out: &mut Queue<Request>) {
    let Some(pending) = d.makings.get(&owner) else {
        unreachable!("making {owner:?} for task {task} keeps its row at its base's answer");
    };
    let Some(number) = pending.entry else {
        unreachable!("making {owner:?} for task {task} has its entry number at its base's answer");
    };
    let resource = to_client(&pending.name, &env.limits).expect("validated held branch");
    let branch = match resource.what {
        skein_forge_client::What::Branch(branch) => branch,
        skein_forge_client::What::Repository
        | skein_forge_client::What::Pull(_)
        | skein_forge_client::What::Issue(_) => unreachable!("goal branch"),
    };
    let reason = match d.repositories.get(&resource.repository) {
        None => Some(b"the repository is not adopted".as_slice()),
        Some(repository) if repository.role == Role::Context => {
            Some(b"the repository is adopted to be read, not written".as_slice())
        }
        Some(repository) if !repository.kinds.branch => {
            Some(b"the repository's adoption takes no branch writes".as_slice())
        }
        Some(_) => None,
    };
    if let Some(reason) = reason {
        let pending = take_making(d, owner, task);
        wake(d, &pending.name, out);
        failed(pending.task, pending.name, reason, out);
        released(d, pending.task, out);
        return;
    }
    if d.entries.contains_key(&number) {
        let pending = take_making(d, owner, task);
        wake(d, &pending.name, out);
        failed(pending.task, pending.name, &entry_in_use(number), out);
        released(d, pending.task, out);
        return;
    }
    let name = pending.name.clone();
    if copy_branch::is_copy(d, &name) && !copy_branch::keep_base(d, task, resource.repository, commit, out) {
        take_making(d, owner, task);
        failed(task, name, b"copy record capacity exhausted", out);
        return;
    }
    let entry = Entry {
        number,
        task,
        repository: resource.repository,
        effect: Effect { write: Write::CreateBranch { branch, commit }, condition: Condition::None },
        start: None,
        attempt: None,
        failures: 0,
        queued: false,
    };
    let plan = super::writes::outbox::plan(d, &env.limits, &entry, None, super::writes::outbox::Pin::NONE)
        .expect("the making's branch name has been admitted");
    let waiter = crate::room::Waiter::Making(owner);
    let blocked = plan.blocked(d);
    if !crate::room::check(d, &env.limits, Some(waiter)) || blocked.is_some() {
        // A passed-over waiter may still have the old turn's read in flight.
        // Keep its place and its pass until its task is released.
        crate::room::block_write(d, waiter, blocked);
        let Some(pending) = d.makings.remove(&owner) else {
            unreachable!("making {owner:?} for task {task} keeps its row when waiting again for room");
        };
        wait_for_room(d, env, owner, pending, out);
        return;
    }
    let pending = take_making(d, owner, task);
    let goal = is_goal(d, &pending.name);
    let caught_up = match d.goal_bases.get(&pending.name) {
        Some(crate::GoalBase::Offered(_) | crate::GoalBase::Source { .. }) => None,
        Some(crate::GoalBase::Parent(_) | crate::GoalBase::Refused(_)) | None => Some(commit),
    };
    let hold = d.holds.get_mut(&pending.name).expect("making's hold");
    hold.writer = Some(Writer::Entry(number));
    if goal {
        hold.caught_up = caught_up;
        hold.dot_goal = DotGoal::Documents;
    }
    save_hold(out, hold.clone());
    plan.admit(d, &entry, out);
    keep_entry(d, entry, Some(number), out);
}

fn entry_in_use(number: u64) -> Box<[u8]> {
    let digits = skein_lib::Decimal::of(number);
    let parts = [b"its outbox entry ".as_slice(), digits.as_bytes(), b" is already in use"];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("entry number words fit");
    }
    let mut words = skein_lib::Writer::new(length);
    for part in parts {
        words.put(part).expect("measured entry number words");
    }
    words.finish()
}

/// A wait keeps its position while giving up its entry number
/// (temper/docs/design/domain/forge/branches.md, 1).
fn wait_for_room(d: &mut Domain, env: &Env<Limits>, owner: Token, mut pending: Making, out: &mut Queue<Request>) {
    if pending.outbox_wait.is_none() {
        pending.outbox_wait = Some(RoomWait { order: crate::room::next_place(d), since: env.wall });
    }
    pending.entry = None;
    pending.read = MakingRead::Branch;
    pending.state = LostReadState::WaitingForOutbox;
    let hold = d.holds.get_mut(&pending.name).expect("making's hold");
    match hold.writer {
        Some(Writer::Entry(_)) => {
            hold.writer = None;
            save_hold(out, hold.clone());
        }
        Some(Writer::Run { .. } | Writer::Lost { .. }) | None => {}
    }
    d.makings.insert(owner, pending).expect("making keeps its room wait slot");
}

fn held_entry(d: &Domain, name: &Name) -> Option<Entry> {
    let hold = d.holds.get(name)?;
    for (_, row) in &d.entries {
        if row.held && row.entry.task == hold.task && makes(&row.entry, name) {
            return Some(row.entry.clone());
        }
    }
    None
}

/// The client's unrecoverable branch creation is conditional for a goal (11.1).
pub(super) fn remake_held(d: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) -> bool {
    let Some(row) = d.entries.get(&number) else { return false };
    let mut name = None;
    for (resource, hold) in &d.holds {
        if row.entry.task == hold.task && makes(&row.entry, resource) && managed(d, resource) {
            name = Some(resource.clone());
            break;
        }
    }
    let Some(name) = name else { return false };
    if copy_branch::is_copy(d, &name) && d.releases.contains_key(&row.entry.task) {
        return false;
    }
    let row = d.entries.get_mut(&number).expect("goal making entry");
    row.held = true;
    emit(
        out,
        Request::Save {
            read_afresh: None,
            release: None,
            record: Stored::Entry { entry: row.entry.clone(), held: true },
        },
    );
    let task = row.entry.task;
    super::erase_flight(d, task, number, out);
    start(d, env, name, None, out);
    true
}

// The root allocates numbers and queues these replies synchronously, in ask order.
pub(super) fn continue_making(d: &mut Domain, env: &Env<Limits>, task: u64, entry: u64, out: &mut Queue<Request>) {
    let mut selected = None;
    for (owner, pending) in &d.makings {
        let requested = match &pending.outbox_wait {
            Some(_) => crate::room::asked(d, crate::room::Waiter::Making(*owner)),
            None => true,
        };
        if pending.task == task && pending.entry.is_none() && pending.read == MakingRead::Branch && requested {
            selected = Some(*owner);
            break;
        }
    }
    let Some(owner) = selected else { return };
    let Some(pending) = d.makings.get(&owner) else {
        unreachable!("selected goal branch making {owner:?} for task {task} waits for its fresh entry");
    };
    if pending.outbox_wait.is_some() {
        crate::room::assert_asked(d, crate::room::Waiter::Making(owner));
    }
    if let Some(kept) = held_entry(d, &pending.name) {
        drop_making(d, owner);
        super::resolve(d, env, kept.number, true, out);
        return;
    }
    let Some(pending) = d.makings.get_mut(&owner) else {
        unreachable!("goal branch making {owner:?} for task {task} keeps its room while starting its read");
    };
    pending.entry = Some(entry);
    read_base(d, env, owner, task, out);
}

pub(super) fn retry_task(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    crate::room::stepping(d, task);
    let mut names = List::with_capacity(env.limits.holds);
    for (name, hold) in &d.holds {
        if hold.task == task && managed(d, name) {
            names.push(name.clone()).expect("bounded goal holds");
        }
    }
    for name in names.into_boxed() {
        start(d, env, name, None, out);
    }
}

pub(crate) fn last_answer(d: &Domain, name: &Name) -> Option<Error> {
    for (_, pending) in &d.makings {
        if &pending.name == name {
            return pending.last_answer;
        }
    }
    None
}

fn read_bound(d: &Domain, pending: &Making) -> Option<Wall> {
    if pending.state == LostReadState::WaitingForOutbox || !held(d, pending) {
        return None;
    }
    // This includes restart and uncertain-outcome readbacks: a creation
    // already kept in the outbox is never failed by the read clock.
    for (_, row) in &d.entries {
        if makes(&row.entry, &pending.name) {
            return None;
        }
    }
    super::outage::wall_bound(d, pending.name.forge, pending.since, d.landing.limits.waits.step)
}

pub(super) fn deadline(d: &Domain) -> Option<Time> {
    let mut next = None;
    for (_, pending) in &d.makings {
        next = skein_lib::earliest(next, pending.retry_at);
    }
    next
}

pub(super) fn read_deadline(d: &Domain) -> Option<Wall> {
    let mut first: Option<Wall> = None;
    for (_, pending) in &d.makings {
        if let Some(at) = read_bound(d, pending) {
            first = Some(match first {
                Some(first) => first.min(at),
                None => at,
            });
        }
    }
    first
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut expired = List::with_capacity(d.makings.len());
    let mut due = skein_lib::Map::with_capacity(d.makings.len());
    for (owner, pending) in &d.makings {
        if let Some(at) = read_bound(d, pending)
            && at <= env.wall
        {
            expired.push(*owner).expect("one bound per making");
        } else if let Some(at) = pending.retry_at
            && at <= env.now
        {
            due.insert((at, *owner), ()).expect("bounded making reads");
        }
    }
    for owner in expired.into_boxed() {
        fail_read_wait(d, env, owner, out);
    }
    for ((_, owner), ()) in &due {
        let pending = d.makings.get_mut(owner).expect("due making read");
        pending.retry_at = None;
        pending.state = LostReadState::WaitingForRoom;
        read_line::join(d, Waiter::Making(*owner), env.now, out);
    }
    if !due.is_empty() {
        d.read_line.wake();
    }
}

fn fail_read_wait(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let pending = expire_making(d, owner);
    d.read_line.wake();
    super::outage::forget_read(d, owner);
    let what = match branch_read(d, &env.limits, &pending) {
        Some((_, branch)) => bytes::concat(&[b"branch ", &branch]),
        None => Box::from(b"the branch tip".as_slice()),
    };
    let last = crate::waits::read_answer(pending.last_answer);
    let reason = crate::waits::stalled_words(b"making", env.limits.waits.step, &what, Some(&last));
    wake(d, &pending.name, out);
    failed(pending.task, pending.name, &reason, out);
    released(d, pending.task, out);
}

pub(super) fn outcome(d: &mut Domain, number: u64, outcome: Outcome, out: &mut Queue<Request>) {
    match outcome {
        Outcome::Uncertain | Outcome::Queued => return,
        Outcome::Made { .. } | Outcome::Failed(_) | Outcome::Raced { .. } | Outcome::Held | Outcome::Withdrawn => {}
    }
    let mut name = None;
    for (resource, hold) in &d.holds {
        let making = match d.entries.get(&number) {
            Some(row) => row.entry.task == hold.task && makes(&row.entry, resource),
            None => false,
        };
        if making && managed(d, resource) {
            name = Some(resource.clone());
            break;
        }
    }
    let Some(name) = name else { return };
    let hold = d.holds.get_mut(&name).expect("making's hold");
    let task = hold.task;
    hold.writer = None;
    save_hold(out, hold.clone());
    let reason = match outcome {
        Outcome::Made { .. } => None,
        Outcome::Failed(error) | Outcome::Raced { why: error, .. } => Some(crate::effect_words::error_words(error)),
        Outcome::Held => Some(Box::from(b"uncertain: the forge cannot safely retry the branch making".as_slice())),
        Outcome::Withdrawn => Some(Box::from(b"branch making withdrawn before completion".as_slice())),
        Outcome::Uncertain | Outcome::Queued => unreachable!("unsettled returned above"),
    };
    if let Some(reason) = reason {
        if !(copy_branch::is_copy(d, &name) && d.releases.contains_key(&task)) {
            failed(task, name.clone(), &reason, out);
        }
    } else if is_goal(d, &name) {
        emit(out, Request::CatchUpMade { name: name.clone() });
    }
    wake(d, &name, out);
}

fn wake(d: &mut Domain, name: &Name, out: &mut Queue<Request>) {
    for (task, row) in &d.changes {
        if row.repository.forge == name.forge
            && row.repository.repository == name.repository
            && crate::items::branch_matches(name, &row.base)
        {
            d.procedure_wakes.insert(*task, true).expect("one pending wake per change");
        }
    }
    let mut closers = List::with_capacity(d.closing.branch_waits.len());
    for (task, branch) in &d.closing.branch_waits {
        if branch == name {
            closers.push(*task).expect("bounded closer waits");
        }
    }
    for task in &closers {
        crate::closer::set_idle(d, *task);
        super::wake_once(out, *task);
    }
}
pub(crate) fn room_failed(d: &mut Domain, owner: Token, reason: &[u8], out: &mut Queue<Request>) {
    let pending = expire_making(d, owner);
    wake(d, &pending.name, out);
    failed(pending.task, pending.name, reason, out);
    released(d, pending.task, out);
}

fn failed(task: u64, resource: Name, reason: &[u8], out: &mut Queue<Request>) {
    emit(out, Request::MakeFailed { task, resource, reason: Box::from(reason) });
}
fn released(d: &Domain, task: u64, out: &mut Queue<Request>) {
    if d.releases.contains_key(&task) {
        emit(out, Request::ContinueRelease { task });
    }
}

pub(super) fn restart(d: &mut Domain, env: &Env<Limits>, since: Wall, out: &mut Queue<Request>) {
    let mut names = List::with_capacity(env.limits.holds);
    for (name, hold) in &d.holds {
        // A made branch's fresh keep judges against its restored record.
        // Only a branch still without its first recorded head needs making.
        let needs_making = if copy_branch::is_copy(d, name) {
            !copy_branch::known_head(d, name, hold.task)
        } else if is_goal(d, name) {
            match d.writes.get(name) {
                Some(row) => row.head.is_none(),
                None => true,
            }
        } else {
            false
        };
        if needs_making {
            names.push(name.clone()).expect("bounded holds");
        }
    }
    for name in names.into_boxed() {
        start_at(d, env, name, None, since, out);
    }
}

pub(crate) fn held(d: &Domain, pending: &Making) -> bool {
    match d.holds.get(&pending.name) {
        Some(hold) => hold.task == pending.task,
        None => false,
    }
}

fn base_branch(
    d: &Domain,
    repository: skein_forge::api::Repository,
    goal: Option<&crate::GoalBase>,
) -> Option<Box<[u8]>> {
    match goal {
        Some(crate::GoalBase::Parent(parent)) => crate::items::branch_bytes(parent),
        Some(crate::GoalBase::Refused(_)) => None,
        Some(crate::GoalBase::Offered(_) | crate::GoalBase::Source { .. }) | None => {
            Some(d.repositories.get(&repository)?.landing.clone())
        }
    }
}

pub(super) fn branch_read(
    d: &Domain,
    limits: &Limits,
    pending: &Making,
) -> Option<(skein_forge::api::Repository, Box<[u8]>)> {
    let resource = to_client(&pending.name, limits)?;
    let branch = match pending.read {
        MakingRead::Base => base_branch(d, resource.repository, d.goal_bases.get(&pending.name))?,
        MakingRead::Source => match d.goal_bases.get(&pending.name)? {
            crate::GoalBase::Source { branch, .. } => branch.clone(),
            crate::GoalBase::Parent(_) | crate::GoalBase::Offered(_) | crate::GoalBase::Refused(_) => return None,
        },
        MakingRead::Branch => match resource.what {
            skein_forge_client::What::Branch(branch) => branch,
            skein_forge_client::What::Repository
            | skein_forge_client::What::Pull(_)
            | skein_forge_client::What::Issue(_) => unreachable!("goal branch"),
        },
    };
    Some((resource.repository, branch))
}

pub(super) fn ask(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let Some(pending) = d.makings.get(&owner) else { return };
    if pending.read != MakingRead::Branch && parent_waiting(d, pending) {
        park_for_parent(d, env, owner, out);
        return;
    }
    let Some((repository, branch)) = branch_read(d, &env.limits, pending) else { return };
    let read = Read::Branch { branch };
    d.makings.get_mut(&owner).expect("selected making read").state = LostReadState::Asked;
    child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(super) fn connected(d: &mut Domain, now: Time, forge: u16, out: &mut Queue<Request>) {
    let mut owners = List::with_capacity(d.makings.capacity());
    for (owner, pending) in &d.makings {
        if pending.name.forge == forge && pending.state == LostReadState::WaitingForConnection {
            owners.push(*owner).expect("bounded making reads");
        }
    }
    for owner in owners.into_boxed() {
        d.makings.get_mut(&owner).expect("collected making read").state = LostReadState::WaitingForRoom;
        read_line::join(d, Waiter::Making(owner), now, out);
    }
}

pub(super) fn retire(d: &mut Domain, forge: u16) {
    let mut owners = List::with_capacity(d.makings.capacity());
    for (owner, pending) in &d.makings {
        if pending.name.forge == forge {
            owners.push(*owner).expect("bounded making reads");
        }
    }
    for owner in owners.into_boxed() {
        drop_making(d, owner);
    }
}

pub(super) fn release_repository(d: &mut Domain, repository: skein_forge::api::Repository) {
    let mut keys = List::with_capacity(d.makings.len());
    for (key, row) in &d.makings {
        if super::release::owns(&row.name, repository) {
            keys.push(*key).expect("bounded makings");
        }
    }
    for key in keys.into_boxed() {
        drop_making(d, key);
    }
}

fn take_making(d: &mut Domain, owner: Token, task: u64) -> Making {
    crate::room::leave(d, crate::room::Waiter::Making(owner));
    d.read_line.leave(Waiter::Making(owner));
    let Some(pending) = d.makings.remove(&owner) else {
        unreachable!("ending goal branch making {owner:?} for task {task} still holds its row");
    };
    assert_eq!(pending.task, task, "ending goal branch making {owner:?} belongs to task {task}");
    pending
}

fn expire_making(d: &mut Domain, owner: Token) -> Making {
    let Some(pending) = d.makings.get(&owner) else {
        unreachable!("expiring goal branch making {owner:?} still has its owner task");
    };
    take_making(d, owner, pending.task)
}

pub(crate) fn drop_making(d: &mut Domain, owner: Token) {
    if let Some(pending) = d.makings.get(&owner) {
        take_making(d, owner, pending.task);
    } else {
        d.read_line.leave(Waiter::Making(owner));
    }
}

pub(crate) fn end_room_waits(d: &mut Domain, task: u64) {
    let mut owners = List::with_capacity(d.makings.len());
    for (owner, pending) in &d.makings {
        if pending.task == task && pending.outbox_wait.is_some() {
            let pushed = owners.push(*owner);
            assert!(pushed.is_ok(), "ending room-waiting making {owner:?} for task {task} fits the collection");
        }
    }
    for owner in owners.into_boxed() {
        take_making(d, owner, task);
    }
}
