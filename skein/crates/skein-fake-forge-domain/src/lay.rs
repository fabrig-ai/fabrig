//! Lay facts without playing their history (skein/docs/design/testing/fakes/forge-laid.md, 2).
//! Only a successful call changes state; none sends effects or draws from the seed.

use alloc::boxed::Box;

use skein_lib::bytes::copy_of;
use skein_lib::{Duration, Env, Map, Set, Time, Wall};

use crate::api::{Check, Error, File, State, What};
use crate::domain::{self, Config, Domain};
use crate::store::{self, Repository, fits};
use crate::{actions, ci, git};

/// A commit of a whole tree.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Commit {
    pub parent: Option<u64>,
    /// A second parent requires a first.
    pub merge_parent: Option<u64>,
    pub tree: Box<[File]>,
    pub message: Box<[u8]>,
    pub ago: Duration,
}

/// Stores a commit, even with an unchanged tree, and answers its id.
pub fn commit(domain: &mut Domain, env: &Env<Config>, commit: Commit) -> Result<u64, Error> {
    let Commit { parent, merge_parent, tree, message, ago } = commit;
    let tree = git::commit_tree(domain, &env.limits.limits, parent, merge_parent, tree, &message)?;
    if domain.made == u64::MAX {
        return Err(Error::Full);
    }
    let time = Wall::from_nanos(env.wall.as_nanos().saturating_sub(ago.as_nanos())).as_secs();
    let id = domain.store(git::Object { parent, merge_parent, tree, message, author: None, committer: None, time })?;
    read_clock(domain, env);
    Ok(id)
}

/// Places a branch at a store commit, uploading both parents' ancestry and
/// moving the heads of its open pull requests, without starting CI.
pub fn branch(domain: &mut Domain, repository: &[u8], branch: &[u8], commit: u64) -> Result<(), Error> {
    let id = domain.id(repository);
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    fits(branch, repository.name_limit)?;
    if !domain.commits.contains_key(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    repository.branches.insert(copy_of(branch), commit).or(Err(Error::Full))?;
    for &number in &repository.following(branch) {
        let item = repository.items.get_mut(&number).expect("a pull request that follows the branch");
        item.pull.as_mut().expect("a pull request").commit = commit;
    }
    git::upload(domain, id, commit);
    Ok(())
}

/// Removes a branch without effects, keeping its commits in the repository.
pub fn drop_branch(domain: &mut Domain, repository: &[u8], branch: &[u8]) -> Result<(), Error> {
    let id = domain.id(repository);
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    if repository.default.as_ref() == branch || !repository.on_branch(branch).is_empty() {
        return Err(Error::Refused);
    }
    repository.branches.remove(branch).ok_or(Error::Missing(What::Branch))?;
    Ok(())
}

/// An issue, or a pull request where `pull` is some.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Item {
    pub number: u64,
    pub author: u64,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub ago: Duration,
    pub pull: Option<Pull>,
}

/// An open or merged pull request.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pull {
    pub head: Box<[u8]>,
    pub base: Box<[u8]>,
    /// The head commit, at the head branch's tip while open.
    pub commit: u64,
    pub merged: Option<Merged>,
}

/// What a pull request's merge made, and when.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Merged {
    pub commit: u64,
    pub ago: Duration,
}

/// Lays an item past the repository's last number. Earlier numbers stay unused.
pub fn item(domain: &mut Domain, env: &Env<Config>, repository: &[u8], item: Item) -> Result<(), Error> {
    let Item { number, author, title, body, ago, pull } = item;
    let limits = &env.limits.limits;
    let id = domain.id(repository);
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if number <= repository.numbered {
        return Err(Error::Exists);
    }
    repository.room()?;
    fits(&title, limits.title_bytes)?;
    fits(&body, limits.body_bytes)?;
    if title.is_empty() {
        return Err(Error::Empty);
    }
    let at = past(domain, env, ago);
    let mut item = store::Item::issue(limits, title, body, author, Set::with_capacity(limits.labels), at);
    if let Some(pull) = pull {
        let base_tip = validate_pull(domain, repository, &pull)?;
        let Pull { head, base, commit, merged } = pull;
        let merged = match merged {
            Some(merged) => {
                item.state = State::Closed;
                item.updated = past(domain, env, merged.ago);
                git::upload(domain, id, commit);
                Some(merged.commit)
            }
            None => None,
        };
        let mut pull = store::Pull::new(limits, head, base, commit, base_tip);
        pull.merged = merged;
        item.pull = Some(pull);
    }
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.number_at(number, item);
    read_clock(domain, env);
    Ok(())
}

fn validate_pull(domain: &Domain, repository: &Repository, pull: &Pull) -> Result<u64, Error> {
    fits(&pull.head, repository.name_limit)?;
    fits(&pull.base, repository.name_limit)?;
    let &base = repository.branches.get(&*pull.base).ok_or(Error::Missing(What::Branch))?;
    match &pull.merged {
        Some(merged) => {
            if !domain.commits.contains_key(&pull.commit) {
                return Err(Error::Missing(What::Commit));
            }
            if !git::is_ancestor(domain, merged.commit, base) {
                return Err(Error::Refused);
            }
        }
        None => {
            let &head = repository.branches.get(&*pull.head).ok_or(Error::Missing(What::Branch))?;
            if head != pull.commit {
                return Err(Error::Stale);
            }
            if repository.open_pull(&pull.head, &pull.base).is_some() {
                return Err(Error::Exists);
            }
            if pull.head == pull.base {
                return Err(Error::NothingToMerge);
            }
        }
    }
    Ok(base)
}

/// A comment on item `number`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Comment {
    pub number: u64,
    pub author: u64,
    pub body: Box<[u8]>,
    pub ago: Duration,
}

/// Lays a comment and answers its id. Only a later comment moves the item's updated time.
pub fn comment(domain: &mut Domain, env: &Env<Config>, repository: &[u8], comment: Comment) -> Result<u64, Error> {
    let Comment { number, author, body, ago } = comment;
    let id = domain.id(repository);
    fits(&body, env.limits.limits.body_bytes)?;
    if body.is_empty() {
        return Err(Error::Empty);
    }
    let comment = domain.comments.checked_add(1).ok_or(Error::Full)?;
    let created = past(domain, env, ago);
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    let item = repository.item_mut(number)?;
    item.comments.insert(comment, store::Comment { author, body, created, edited: None }).or(Err(Error::Full))?;
    let later = created > item.updated;
    repository.comments.insert(comment, number).expect("the index has room for every comment");
    if later {
        repository.touch(number, created);
    }
    domain.comments = comment;
    read_clock(domain, env);
    Ok(comment)
}

/// A head's checks, one job per context of the repository's checks, in their order.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Head {
    pub commit: u64,
    /// The user who pushed the commit.
    pub by: u64,
    /// When its CI started.
    pub ago: Duration,
    pub jobs: Box<[Job]>,
}

/// An ended verdict, a running timer, or a job waiting for its predecessor.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Job {
    Ended { verdict: Check, ago: Duration },
    Running { left: Duration },
    Blocked,
}

/// Lays a head's checks once, binding the run to its lowest-numbered open pull request.
pub fn checks(domain: &mut Domain, env: &Env<Config>, repository: &[u8], head: Head) -> Result<(), Error> {
    let Head { commit, by, ago, jobs } = head;
    let id = domain.id(repository);
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if !repository.has.contains(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    if repository.statuses.contains_key(&commit) {
        return Err(Error::Exists);
    }
    validate_jobs(repository, &jobs)?;
    let at = past(domain, env, ago);
    if !jobs.is_empty() {
        let capacity = env.limits.limits.contexts;
        let count = u32::try_from(jobs.len()).or(Err(Error::Full))?;
        if count > capacity
            || repository.statuses.len() == repository.statuses.capacity()
            || repository.runs.len() == repository.runs.capacity()
            || domain.runs == u64::MAX
            || repository.run_number == u64::MAX
            || domain.jobs.checked_add(u64::from(count)).is_none()
        {
            return Err(Error::Full);
        }
        let pull = repository.heads(commit).as_slice().first().copied();
        let repository = domain.repositories.get_mut(id).expect("a CI repository");
        repository.statuses.insert(commit, Map::with_capacity(capacity)).expect("room checked before laying");
        actions::start(domain, id, commit, by, pull, at);
        for (index, job) in jobs.into_iter().enumerate() {
            let context = u32::try_from(index).expect("bounded contexts");
            let (state, at) = match job {
                Job::Ended { verdict, ago } => {
                    let repository = domain.repositories.get_mut(id).expect("a CI repository");
                    actions::verdict(repository, commit, context, verdict);
                    (verdict, past(domain, env, ago))
                }
                Job::Running { left } => {
                    ci::waiting(domain, id, commit, context, None);
                    ci::arm(domain, env, id, commit, context, left);
                    (Check::Pending, at)
                }
                Job::Blocked => (Check::Pending, at),
            };
            let repository = domain.repositories.get_mut(id).expect("a CI repository");
            let name = repository.checks.contexts.get(index).expect("one job per context");
            let status = ci::job_status(repository, commit, name, state, env.limits.ci, at);
            let statuses = repository.statuses.get_mut(&commit).expect("the admission reserved statuses");
            statuses.insert(copy_of(name), status).expect("one status per context fits");
        }
    }
    read_clock(domain, env);
    Ok(())
}

fn validate_jobs(repository: &Repository, jobs: &[Job]) -> Result<(), Error> {
    let contexts = &repository.checks.contexts;
    if contexts.len() != jobs.len() {
        return Err(Error::Refused);
    }
    let sequenced = repository.checks.sequence.is_some();
    let mut running = false;
    for (index, (name, job)) in contexts.iter().zip(jobs).enumerate() {
        for previous in contexts.iter().take(index) {
            if previous == name {
                return Err(Error::Refused);
            }
        }
        match job {
            Job::Ended { verdict, .. } => {
                if *verdict == Check::Pending || (sequenced && running) {
                    return Err(Error::Refused);
                }
            }
            Job::Running { .. } => {
                if sequenced && running {
                    return Err(Error::Refused);
                }
                running = true;
            }
            Job::Blocked => {
                if !sequenced || !running {
                    return Err(Error::Refused);
                }
            }
        }
    }
    Ok(())
}

fn past(domain: &Domain, env: &Env<Config>, ago: Duration) -> Time {
    let before = Time::from_nanos(env.now.as_nanos().saturating_sub(ago.as_nanos()));
    // A restored clock can start ahead of this world's clock. Keep each offset
    // relative to that reading, rather than pinning every historical fact to it.
    let floor = Time::from_nanos(domain.floor.as_nanos().saturating_sub(ago.as_nanos()));
    domain::time(&env.limits, before).max(domain::stamp(&env.limits, floor))
}

fn read_clock(domain: &mut Domain, env: &Env<Config>) {
    domain.clock = domain::clock(env).max(domain.floor);
    domain.wall = env.wall;
    domain.now = env.now;
}
