//! The forge's git, the remote side: each repository's branches and the
//! commits it has, over one store where a commit has up to two parents and a tree of
//! paths to contents, named by a count so a seed replays to the same names.
//!
//! It keeps git's rules: a push moves a branch only by a fast-forward, or
//! creates it, and is otherwise rejected, leaving the branch where it is; a
//! branch made for a base is only made where none is, never moved. A world
//! scripts the rest: a repository that cannot be reached, one that refuses
//! what is pushed to it, and another party advancing a branch, after which a
//! push from where the branch was is rejected.
//!
//! Every move of a branch is observed, starts CI on its new head, and moves
//! the head of each open pull request that follows the branch.

use alloc::boxed::Box;
use core::ops::Bound::{Included, Unbounded};

use skein_lib::bytes::copy_of;
use skein_lib::{Env, Id, List, Map, Queue, Set};

use crate::api::{Answer, Change, Created, Error, File, Git, Head, Permission, Pushed, Want, What};
use crate::domain::{self, Config, Domain};
use crate::hooks::{self, Hook};
use crate::limits::Limits;
use crate::observe::Observation;
use crate::store::{Repository, fits};
use crate::{ci, issues};

/// Files by their paths, with their content.
pub type Tree = Map<Box<[u8]>, Box<[u8]>>;

/// The author or committer retained for a contents API commit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Signature {
    pub name: Box<[u8]>,
    pub email: Box<[u8]>,
}

/// A commit: its first parent, unless it is a repository's first, its
/// optional merge parent, and its tree,
/// files by their paths.
#[derive(Debug)]
pub struct Object {
    pub parent: Option<u64>,
    /// The second parent of a merge, preserved even when its tree is unchanged.
    pub merge_parent: Option<u64>,
    pub tree: Tree,
    /// Opaque commit message bytes, bounded by the fixture.
    pub message: Box<[u8]>,
    pub author: Option<Signature>,
    pub committer: Option<Signature>,
    pub time: u64,
}

impl Domain {
    /// Names `object` in the store, or refuses it when the store is full.
    pub(crate) fn store(&mut self, object: Object) -> Result<u64, Error> {
        if self.commits.len() >= self.commits.capacity() {
            return Err(Error::Full);
        }
        let commit = self.made.checked_add(1).expect("names do not run out");
        self.commits.insert(commit, object).expect("checked for room above");
        self.made = commit;
        Ok(commit)
    }
}

/// Validates the parents and message and builds the tree for a commit-tree call.
pub(crate) fn commit_tree(
    domain: &Domain,
    limits: &Limits,
    parent: Option<u64>,
    merge_parent: Option<u64>,
    files: Box<[File]>,
    message: &[u8],
) -> Result<Tree, Error> {
    if parent.is_none() && merge_parent.is_some() {
        return Err(Error::Missing(What::Commit));
    }
    for commit in parent.into_iter().chain(merge_parent) {
        if !domain.commits.contains_key(&commit) {
            return Err(Error::Missing(What::Commit));
        }
    }
    let tree = tree(limits, files)?;
    fits(message, message_limit(limits)?)?;
    Ok(tree)
}

pub(crate) fn message_limit(limits: &Limits) -> Result<u32, Error> {
    let bytes = limits.title_bytes.checked_add(limits.body_bytes).ok_or(Error::TooLarge)?;
    bytes.checked_add(2).ok_or(Error::TooLarge)
}

/// The tree `files` describe, or why it is past the limits.
pub(crate) fn tree(limits: &Limits, files: Box<[File]>) -> Result<Tree, Error> {
    let mut tree = Map::with_capacity(limits.files);
    for File { path, content } in files {
        fits(&path, limits.name_bytes)?;
        fits(&content, limits.content_bytes)?;
        if tree.insert(path, content).is_err() {
            return Err(Error::TooLarge);
        }
    }
    Ok(tree)
}

pub(crate) fn copy_tree(limits: &Limits, tree: &Tree) -> Tree {
    let mut copy = Map::with_capacity(limits.files);
    for (path, content) in tree {
        copy.insert(copy_of(path), copy_of(content)).expect("a copy of a tree fits as it did");
    }
    copy
}

/// Whether two trees hold the same files.
pub(crate) fn same(a: &Tree, b: &Tree) -> bool {
    a.len() == b.len() && a.iter().eq(b.iter())
}

/// Whether `ancestor` is `commit` or one of its ancestors. No history is
/// longer than the store.
pub(crate) fn is_ancestor(domain: &Domain, ancestor: u64, commit: u64) -> bool {
    let mut at = Some(commit);
    for _ in 0..=domain.commits.len() {
        let Some(current) = at else { return false };
        if current == ancestor {
            return true;
        }
        let object = domain.commits.get(&current).expect("a commit of the store");
        if object.merge_parent.is_some() {
            return ancestors(domain, current).contains(&ancestor);
        }
        at = object.parent;
    }
    false
}

/// The newest commit both `a` and `b` descend from, if they share one.
pub(crate) fn merge_base(domain: &Domain, a: u64, b: u64) -> Option<u64> {
    let mut history = Set::with_capacity(domain.commits.len());
    let mut at = Some(b);
    for _ in 0..=domain.commits.len() {
        let Some(current) = at else { break };
        let object = domain.commits.get(&current).expect("a commit of the store");
        if object.merge_parent.is_some() {
            drop(history);
            return graph_base(domain, a, b);
        }
        history.insert(current).expect("a history no longer than the store");
        at = object.parent;
    }
    let mut at = Some(a);
    for _ in 0..=domain.commits.len() {
        let current = at?;
        let object = domain.commits.get(&current).expect("a commit of the store");
        if object.merge_parent.is_some() {
            drop(history);
            return graph_base(domain, a, b);
        }
        if history.contains(&current) {
            return Some(current);
        }
        at = object.parent;
    }
    None
}

fn graph_base(domain: &Domain, a: u64, b: u64) -> Option<u64> {
    let ours = ancestors(domain, a);
    let theirs = ancestors(domain, b);
    let mut newest = None;
    // Commit names grow with creation. A shared descendant is newer than
    // every shared ancestor; unrelated common bases use a deterministic tie.
    for &commit in &ours {
        if theirs.contains(&commit) {
            newest = Some(commit);
        }
    }
    newest
}

/// Traverse both parents without recursion. Each object enters the work
/// list once, so scratch is bounded by the store, including converging DAGs.
pub(crate) fn ancestors(domain: &Domain, commit: u64) -> Set<u64> {
    let mut found = Set::with_capacity(domain.commits.len());
    let mut todo = Queue::with_capacity(domain.commits.len());
    found.insert(commit).expect("a commit of the store");
    todo.push(commit);
    for _ in 0..domain.commits.len() {
        let Some(current) = todo.pop() else { return found };
        let object = domain.commits.get(&current).expect("parents are commits of the store");
        for parent in [object.parent, object.merge_parent] {
            if let Some(parent) = parent
                && found.insert(parent).expect("a history no longer than the store")
            {
                todo.push(parent);
            }
        }
    }
    assert!(todo.is_empty(), "each stored object is queued at most once");
    found
}

/// The first merge on the ancestry path from `head` to `tip`, or `head`
/// for a fast-forward (testing/fakes/forge.md, 2.3). Commit names grow in
/// creation order, so parents precede children even on converging paths.
fn manual_merge_commit(domain: &Domain, head: u64, tip: u64) -> Option<u64> {
    if !is_ancestor(domain, head, tip) {
        return None;
    }
    for &commit in &ancestors(domain, tip) {
        let object = domain.commits.get(&commit).expect("a commit of the store");
        if commit != head && object.merge_parent.is_some() && is_ancestor(domain, head, commit) {
            return Some(commit);
        }
    }
    Some(head)
}

/// What git asks of the repository `id`, as `user`.
pub(crate) fn serve(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    git: Git,
    workflows: Workflows,
) -> Result<Answer, Error> {
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if !repository.reachable {
        return Err(Error::Unreachable);
    }
    match git {
        Git::Clone => {
            repository.require(user, Permission::Read)?;
            let mut branches = List::with_capacity(repository.branches.len());
            for (branch, &commit) in &repository.branches {
                branches.push(Head { branch: copy_of(branch), commit }).expect("a list as long as the branches");
            }
            Ok(Answer::Cloned { default: copy_of(&repository.default), branches: branches.into_boxed() })
        }
        Git::Fetch { want } => {
            repository.require(user, Permission::Read)?;
            let found = match want {
                Want::Branch(branch) => repository.branches.get(&*branch).copied().ok_or(What::Branch),
                Want::Ref(reference) => repository.refs.get(&*reference).copied().ok_or(What::Commit),
                Want::Commit(commit) => {
                    if repository.has.contains(&commit) {
                        Ok(commit)
                    } else {
                        Err(What::Commit)
                    }
                }
                Want::Default => repository.branches.get(&*repository.default).copied().ok_or(What::Branch),
            };
            match found {
                Ok(commit) => Ok(Answer::Commit(commit)),
                Err(what) => Err(Error::Missing(what)),
            }
        }
        Git::Push { branch, commit, expected } => {
            push(domain, env, id, user, &branch, Transfer { commit, workflows }, Update::FastForward(expected))
        }
        Git::PushWithLease { branch, commit, expected } => {
            push(domain, env, id, user, &branch, Transfer { commit, workflows }, Update::WithLease(expected))
        }
        Git::Create { branch, commit } => create_branch(domain, env, id, user, &branch, Transfer { commit, workflows }),
        Git::PushNew { branch, commit } => push_new(domain, env, id, user, &branch, Transfer { commit, workflows }),
        Git::PushRef { reference, commit, expected } => {
            push_ref(domain, env, id, user, reference, Transfer { commit, workflows }, expected)
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Workflows {
    Allowed,
    Restricted,
}

#[derive(Clone, Copy)]
struct Transfer {
    commit: u64,
    workflows: Workflows,
}
impl Transfer {
    fn check(self, domain: &Domain, repository: &Repository) -> Result<(), Error> {
        match self.workflows {
            Workflows::Allowed => Ok(()),
            Workflows::Restricted => check_workflows(domain, repository, self.commit),
        }
    }
}

/// Check both parents' incoming histories. The repository already has the
/// ancestry of each object it knows, so no known object needs looking at.
fn check_workflows(domain: &Domain, repository: &Repository, tip: u64) -> Result<(), Error> {
    if repository.has.contains(&tip) {
        return Ok(());
    }
    let mut seen = Set::with_capacity(domain.commits.len());
    let mut pending = Queue::with_capacity(domain.commits.len());
    seen.insert(tip).expect("room for the tip");
    pending.push(tip);
    let mut first = None;
    for _ in 0..domain.commits.len() {
        let Some(commit) = pending.pop() else { break };
        let object = domain.commits.get(&commit).expect("a commit of the store");
        if let Some(path) = workflow_change(domain, commit) {
            first = Some(match first {
                Some(prior) => core::cmp::min(prior, path),
                None => path,
            });
        }
        for parent in [object.parent, object.merge_parent] {
            if let Some(parent) = parent
                && !repository.has.contains(&parent)
                && seen.insert(parent).expect("an incoming history no longer than the store")
            {
                pending.push(parent);
            }
        }
    }
    match first {
        Some(path) => Err(Error::Workflows { path: copy_of(path) }),
        None => Ok(()),
    }
}

/// Compare each commit with its first parent's tree (or the empty tree).
/// In path order, find the first addition, edit or deletion of a workflow.
fn workflow_change(domain: &Domain, commit: u64) -> Option<&[u8]> {
    const PREFIX: &[u8] = b".github/workflows/";
    let object = domain.commits.get(&commit).expect("a commit of the store");
    #[expect(clippy::manual_map, reason = "step code spells out optional parents without closures")]
    let before = match object.parent {
        Some(parent) => Some(&domain.commits.get(&parent).expect("a parent of the store").tree),
        None => None,
    };
    let mut first = None;
    for (path, content) in object.tree.range::<[u8], _>((Included(PREFIX), Unbounded)) {
        if !path.starts_with(PREFIX) {
            break;
        }
        let same = match before {
            Some(before) => before.get(path.as_ref()) == Some(content),
            None => false,
        };
        if !same {
            first = Some(path.as_ref());
            break;
        }
    }
    let Some(before) = before else { return first };
    for (path, _) in before.range::<[u8], _>((Included(PREFIX), Unbounded)) {
        if !path.starts_with(PREFIX) {
            break;
        }
        if let Some(first) = first
            && path.as_ref() >= first
        {
            break;
        }
        if !object.tree.contains_key(path.as_ref()) {
            return Some(path);
        }
    }
    first
}

#[derive(Clone, Copy)]
enum Update {
    FastForward(Option<u64>),
    WithLease(u64),
}

/// Moves `branch` to `commit`, subject to policy and the update's lease.
fn push(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    branch: &[u8],
    transfer: Transfer,
    update: Update,
) -> Result<Answer, Error> {
    let commit = transfer.commit;
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    fits(branch, env.limits.limits.name_bytes)?;
    if repository.refusing {
        return Err(Error::Refused);
    }
    if repository.is_protected(branch) {
        return Err(Error::Protected);
    }
    if !domain.commits.contains_key(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    let tip = repository.branches.get(branch).copied();
    let expected = match update {
        Update::FastForward(expected) => expected,
        Update::WithLease(expected) => Some(expected),
    };
    if let Some(expected) = expected
        && tip != Some(expected)
    {
        domain.observations.push(Observation::Rejected {
            repository: copy_of(&repository.name),
            branch: copy_of(branch),
            commit,
            by: user,
        });
        return Ok(Answer::Pushed(Pushed::Rejected));
    }
    match tip {
        Some(tip) => {
            if let Update::FastForward(_) = update
                && !is_ancestor(domain, tip, commit)
            {
                let observation = Observation::Rejected {
                    repository: copy_of(&repository.name),
                    branch: copy_of(branch),
                    commit,
                    by: user,
                };
                domain.observations.push(observation);
                return Ok(Answer::Pushed(Pushed::Rejected));
            }
            if tip == commit {
                return Ok(Answer::Pushed(Pushed::Pushed));
            }
        }
        None => {
            if repository.branches.len() >= repository.branches.capacity() {
                return Err(Error::Full);
            }
        }
    }
    transfer.check(domain, repository)?;
    upload(domain, id, commit);
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.branches.insert(copy_of(branch), commit).expect("checked for room above");
    moved(domain, env, id, branch, tip, commit, user);
    Ok(Answer::Pushed(Pushed::Pushed))
}

/// A non-branch ref is written only under its exact lease, and writing it
/// transfers objects without running the branch's move effects.
fn push_ref(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    reference: Box<[u8]>,
    transfer: Transfer,
    expected: Option<u64>,
) -> Result<Answer, Error> {
    let commit = transfer.commit;
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    fits(&reference, env.limits.limits.name_bytes)?;
    if repository.refusing || !other_ref(&reference) {
        return Err(Error::Refused);
    }
    if repository.refs.get(reference.as_ref()).copied() != expected {
        return Err(Error::Stale);
    }
    if !domain.commits.contains_key(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    if expected.is_none() && repository.refs.len() == repository.refs.capacity() {
        return Err(Error::Full);
    }
    transfer.check(domain, repository)?;
    upload(domain, id, commit);
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.refs.insert(reference, commit).expect("an existing ref or room for a new one");
    Ok(Answer::Pushed(Pushed::Pushed))
}

pub(crate) fn other_ref(reference: &[u8]) -> bool {
    reference.starts_with(b"refs/")
        && reference.len() > b"refs/".len()
        && !reference.starts_with(b"refs/heads/")
        && !reference.starts_with(b"refs/tags/")
}

pub(crate) fn upload(domain: &mut Domain, id: Id<Repository>, commit: u64) {
    // The repository takes the commit and those before it it lacks.
    let mut next = Some(commit);
    for _ in 0..=domain.commits.len() {
        let Some(pushed) = next else { break };
        let object = domain.commits.get(&pushed).expect("a commit of the store");
        if object.merge_parent.is_some() {
            let history = ancestors(domain, pushed);
            let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
            for &ancestor in &history {
                repository.has.insert(ancestor).expect("a repository has room for every commit");
            }
            break;
        }
        next = object.parent;
        let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
        if !repository.has.insert(pushed).expect("a repository has room for every commit") {
            break;
        }
    }
}

/// Creates `branch` at `commit`, only where none is.
pub(crate) fn create(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    branch: &[u8],
    commit: u64,
) -> Result<Answer, Error> {
    create_branch(domain, env, id, user, branch, Transfer { commit, workflows: Workflows::Allowed })
}

fn create_branch(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    branch: &[u8],
    transfer: Transfer,
) -> Result<Answer, Error> {
    let commit = transfer.commit;
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    fits(branch, env.limits.limits.name_bytes)?;
    if repository.refusing {
        return Err(Error::Refused);
    }
    if repository.is_protected(branch) {
        return Err(Error::Protected);
    }
    if !repository.has.contains(&commit) {
        // Create still requires a commit already in the repository. If the
        // caller supplies a store-only commit, report a workflow refusal
        // before the missing-commit answer, without taking any objects.
        if domain.commits.contains_key(&commit) {
            transfer.check(domain, repository)?;
        }
        return Err(Error::Missing(What::Commit));
    }
    if repository.branches.contains_key(branch) {
        return Ok(Answer::Branch(Created::Exists));
    }
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    if repository.branches.insert(copy_of(branch), commit).is_err() {
        return Err(Error::Full);
    }
    moved(domain, env, id, branch, None, commit, user);
    Ok(Answer::Branch(Created::Created))
}

/// Deletes `branch`, which is neither the default nor protected, closing
/// the open pull requests whose head or base it is.
pub(crate) fn delete(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    branch: &[u8],
) -> Result<Answer, Error> {
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    if *repository.default == *branch || repository.is_protected(branch) {
        return Err(Error::Protected);
    }
    let Some(at) = repository.branches.remove(branch) else {
        return Err(Error::Missing(What::Branch));
    };
    let closing = repository.on_branch(branch);
    let observation =
        Observation::Deleted { repository: copy_of(&repository.name), branch: copy_of(branch), at, by: user };
    domain::changed(domain, env, id, observation, Hook::push(branch, None, user));
    // As Forgejo does, the open pull requests from or into it close.
    for &number in &closing {
        issues::shut(domain, env, id, number, user);
    }
    Ok(Answer::Done)
}

/// `branch` of the repository `id` moved from `from` to `to`, by `by`: the
/// open pull requests that follow it move with it, and CI starts on it.
pub(crate) fn moved(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    branch: &[u8],
    from: Option<u64>,
    to: u64,
    by: u64,
) {
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    let observation =
        Observation::Moved { repository: copy_of(&repository.name), branch: copy_of(branch), from, to, by };
    let following = repository.following(branch);
    let affected = repository.on_branch(branch);
    if domain.lag.is_some() {
        for &number in &affected {
            let repository = domain.repositories.get(id).expect("a repository of the forge");
            let pull = repository.items.get(&number).expect("an affected pull").pull.as_ref().expect("a pull request");
            let (fault, base) = if *pull.head == *branch {
                (crate::Fault::HeadBehind, repository.branches.get(&*pull.base).copied())
            } else {
                (crate::Fault::BaseBehind, from)
            };
            crate::lag::start(domain, env, id, number, base, to, fault);
        }
    }
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    for &number in &following {
        let item = repository.items.get_mut(&number).expect("a pull request that follows the branch");
        let pull = item.pull.as_mut().expect("a pull request");
        pull.follow(to, repository.branches.get(&*pull.base).copied());
        repository.touch(number, domain::clock(env).max(domain.floor));
    }
    for &number in &affected {
        let span = if env.limits.settle_min == env.limits.settle_max {
            env.limits.settle_min
        } else {
            crate::faults::draw(domain, env.limits.settle_min, env.limits.settle_max)
        };
        let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
        let item = repository.items.get_mut(&number).expect("an open pull on the branch");
        item.pull.as_mut().expect("a pull request").checked = domain::clock(env).max(domain.floor).saturating_add(span);
    }
    domain::changed(domain, env, id, observation, Hook::push(branch, Some(to), by));
    for &number in &following {
        hooks::notify(domain, env, id, Hook::item(Change::Pull, number, by));
    }
    ci::start(domain, env, id, to, by);
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if repository.manual_merges.autodetect_manual_merge {
        for &number in &affected {
            let repository = domain.repositories.get(id).expect("a repository of the forge");
            let item = repository.items.get(&number).expect("an affected pull");
            let pull = item.pull.as_ref().expect("a pull request");
            if *pull.base == *branch
                && let Some(commit) = manual_merge_commit(domain, pull.commit, to)
            {
                crate::pulls::mark_merged(domain, env, id, number, commit, by);
            }
        }
    }
}

/// Uploads a commit only under an empty branch lease (testing/fakes/forge.md, 3).
fn push_new(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    branch: &[u8],
    transfer: Transfer,
) -> Result<Answer, Error> {
    let commit = transfer.commit;
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    fits(branch, env.limits.limits.name_bytes)?;
    if repository.refusing {
        return Err(Error::Refused);
    }
    if repository.is_protected(branch) {
        return Err(Error::Protected);
    }
    if !domain.commits.contains_key(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    if let Some(head) = repository.branches.get(branch) {
        return Ok(Answer::PushNew { existing: Some(*head) });
    }
    // No domain call interleaves the empty-lease check and this upload.
    let Answer::Pushed(Pushed::Pushed) = push(domain, env, id, user, branch, transfer, Update::FastForward(None))?
    else {
        unreachable!("an absent branch accepts its store commit")
    };
    Ok(Answer::PushNew { existing: None })
}
