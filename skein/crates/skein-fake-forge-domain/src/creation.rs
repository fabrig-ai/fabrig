//! Repository and contents creation in the shared git store (testing/fakes/forgejo.md, 1).
#[path = "copy.rs"]
pub(crate) mod copy;

use crate::{
    Config, Domain, Signature,
    api::{Answer, Error, What},
    git::{self, Object},
    store::{Repository, fits},
};
use alloc::boxed::Box;
use skein_lib::{Env, Map, bytes::copy_of};

/// Makes a repository's first main commit, or leaves an existing name alone.
/// `owner` is the organization owner's account; the protocol keeps its namespace.
pub fn create_repository(
    domain: &mut Domain,
    config: &Config,
    id: u32,
    name: &[u8],
    repository: &[u8],
    owner: u64,
) -> Result<u64, Error> {
    if domain.names.contains_key(name) {
        return Err(Error::Exists);
    }
    let limits = &config.limits;
    fits(name, limits.name_bytes)?;
    let mut readme = skein_lib::Writer::new(repository.len().checked_add(3).ok_or(Error::TooLarge)?);
    readme.put(b"# ").expect("readme prefix");
    readme.put(repository).expect("readme name");
    readme.put(b"\n").expect("readme newline");
    let readme = readme.finish();
    fits(&readme, limits.content_bytes)?;
    fits(b"README.md", limits.name_bytes)?;
    fits(b"main", limits.name_bytes)?;
    if id == 0
        || limits.files == 0
        || limits.branches == 0
        || limits.users == 0
        || domain.repositories.len() == domain.repositories.capacity()
        || domain.commits.len() == domain.commits.capacity()
    {
        return Err(Error::Full);
    }
    for (_, existing) in &domain.names {
        if domain.repositories.get(*existing).expect("named repository").id == id {
            return Err(Error::Exists);
        }
    }
    crate::ci::validate_sequence(&config.made_checks, limits)?;
    let mut tree = Map::with_capacity(limits.files);
    tree.insert(copy_of(b"README.md"), readme).expect("room for readme");
    let first = domain.store(Object {
        time: domain.wall.as_secs(),
        parent: None,
        merge_parent: None,
        tree,
        message: Box::new([]),
        author: None,
        committer: None,
    })?;
    let checks = config.made_checks.clone();
    let mut stored = Repository::new(limits, copy_of(name), copy_of(b"main"), first, checks, None, false);
    stored.workflows.clone_from(&config.made_workflows);
    stored.manual_merges = config.made_manual_merges;
    stored.id = id;
    stored.permissions.insert(owner, crate::api::Permission::Admin).expect("owner room");
    let slot = domain.repositories.insert(stored).expect("repository room checked");
    domain.names.insert(copy_of(name), slot).expect("one name per repository");
    Ok(first)
}

/// Makes an empty private copy destination, without a commit, branch or fault.
/// The protocol keeps its organization namespace and privacy; `owner` is its account.
pub fn create_empty_repository(domain: &mut Domain, config: &Config, name: &[u8], owner: u64) -> Result<(), Error> {
    if domain.names.contains_key(name) {
        return Err(Error::Exists);
    }
    let limits = &config.limits;
    fits(name, limits.name_bytes)?;
    fits(b"main", limits.name_bytes)?;
    if limits.users == 0 || domain.repositories.is_full() {
        return Err(Error::Full);
    }
    let mut last = 0;
    for (_, repository) in &domain.repositories {
        last = last.max(repository.id);
    }
    let id = last.checked_add(1).ok_or(Error::Full)?;
    crate::ci::validate_sequence(&config.made_checks, limits)?;
    let checks = config.made_checks.clone();
    let mut stored = Repository::empty(limits, copy_of(name), copy_of(b"main"), checks, None, false);
    stored.workflows.clone_from(&config.made_workflows);
    stored.manual_merges = config.made_manual_merges;
    stored.id = id;
    stored.permissions.insert(owner, crate::api::Permission::Admin).expect("owner room");
    let slot = domain.repositories.insert(stored).expect("repository room checked");
    domain.names.insert(copy_of(name), slot).expect("one name per repository");
    Ok(())
}

/// Copies the public repository `source` whole into the private `owner/name`, at once: the branches and
/// commits are the source's, `account` holds admin on the copy, and the source is not touched. Returns
/// the copy's forge id. The protocol keeps its organization namespace; `account` is its owner's.
///
/// # Errors
/// `Missing` for a source the domain does not have, `Exists` for a name taken, `TooLarge` and `Full`
/// as the domain's copy refuses them.
pub fn copy_repository(
    domain: &mut Domain,
    env: &Env<Config>,
    source: &[u8],
    owner: &[u8],
    name: &[u8],
    account: u64,
) -> Result<u32, Error> {
    let (from, to, _) = copy::admit(domain, env, source, account, owner, name, false)?;
    let Answer::Copied { repository, .. } = copy::fill(domain, from, to)? else {
        unreachable!("a copy answers Copied")
    };
    Ok(repository)
}

/// Frees the name of `repository` and retires it with its permissions; whoever asks may.
///
/// # Errors
/// `Missing` for a repository the domain does not have.
pub fn delete_repository(domain: &mut Domain, repository: &[u8]) -> Result<(), Error> {
    let id = *domain.names.get(repository).ok_or(Error::Missing(What::Repository))?;
    copy::drop_name(domain, id);
    Ok(())
}

/// Commits an absent file on an existing branch and retains both signatures.
/// An existing path returns `Exists` without moving the branch or adding an object.
#[expect(clippy::too_many_arguments, reason = "the contents operation carries its branch, file, message and signature")]
pub fn create_file(
    domain: &mut Domain,
    env: &Env<Config>,
    repository: &[u8],
    branch: &[u8],
    path: &[u8],
    content: &[u8],
    message: &[u8],
    author: Signature,
    by: u64,
) -> Result<u64, Error> {
    let limits = &env.limits.limits;
    fits(path, limits.name_bytes)?;
    fits(content, limits.content_bytes)?;
    let message_bytes = limits.title_bytes.checked_add(limits.body_bytes).ok_or(Error::TooLarge)?;
    fits(message, message_bytes.checked_add(2).ok_or(Error::TooLarge)?)?;
    fits(&author.name, limits.name_bytes)?;
    fits(&author.email, limits.name_bytes)?;
    let id = *domain.names.get(repository).ok_or(Error::Missing(What::Repository))?;
    let stored = domain.repositories.get(id).expect("named repository");
    stored.require(by, crate::api::Permission::Write)?;
    let tip = *stored.branches.get(branch).ok_or(Error::Missing(What::Branch))?;
    let object = domain.commits.get(&tip).expect("branch commit");
    if object.tree.contains_key(path) {
        return Err(Error::Exists);
    }
    if object.tree.len() == object.tree.capacity() {
        return Err(Error::Full);
    }
    let mut tree = git::copy_tree(limits, &object.tree);
    tree.insert(copy_of(path), copy_of(content)).expect("file room checked");
    let commit = domain.store(Object {
        time: domain.wall.as_secs(),
        parent: Some(tip),
        merge_parent: None,
        tree,
        message: copy_of(message),
        committer: Some(author.clone()),
        author: Some(author),
    })?;
    let stored = domain.repositories.get_mut(id).expect("named repository");
    stored.has.insert(commit).expect("room for every commit");
    stored.branches.insert(copy_of(branch), commit).expect("existing branch");
    git::moved(domain, env, id, branch, Some(tip), commit, by);
    Ok(commit)
}
