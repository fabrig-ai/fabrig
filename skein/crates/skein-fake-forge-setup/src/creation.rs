//! What a Forgejo answers Create's repository and file requests, read from and written to the
//! domain's own repositories and their git: the repository an administrator makes in an
//! organization has its first commit on `main`, as Forgejo's auto-init gives it, and a file the
//! plan puts there is a commit on the branch, in the domain's store, for any later call to see.
//!
//! The domain's accounts hold the repositories: an organization repository's account is the
//! organization's owner, and a site administrator writes wherever the account does.
use crate::{
    replies::refused,
    repositories::{HTML, at_path},
};
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, Signature, users};
use skein_forge::forgejo::{
    document::{self as forgejo_document, Document},
    id::{ObjectFormat, ObjectId},
    request::{Repo, Request},
};
use skein_forge_setup::plan::Reply;
use skein_lib::{Env, bytes};

/// The answer to one of Create's requests; any other has no route.
#[expect(clippy::wildcard_enum_match_arm, reason = "Create sends these requests; the rest are no route")]
pub(crate) fn answer(
    domain: &mut fake::Domain,
    env: &Env<fake::Config>,
    caller: &users::User,
    request: &Request,
) -> Reply {
    match request {
        Request::CreateRepository { org, name, .. } => make(domain, &env.limits, org, name),
        Request::Branch { at, name } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            match domain.branch(&found.full, name) {
                Some(commit) => Reply::Document(Box::new(Document::Branch(forgejo_document::Branch {
                    name: name.clone(),
                    commit: object(commit),
                    effective_branch_protection_name: None,
                }))),
                None => Reply::Status(404),
            }
        }
        Request::Raw { at, path, reference } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            let commit = match reference.format {
                ObjectFormat::Sha1 => fake::commit_count(&reference.bytes),
                ObjectFormat::Sha256 => None,
            };
            let object = match commit {
                Some(commit) if domain.has(&found.full).contains(&commit) => domain.object(commit),
                Some(_) | None => None,
            };
            match object {
                Some(object) if object.tree.contains_key(path.as_ref()) => Reply::Empty,
                Some(_) | None => Reply::Status(404),
            }
        }
        Request::CreateFile { at, path, branch, content, message, author } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            let by = account(domain, at).unwrap_or(caller.id);
            let signature = Signature { name: author.name.clone(), email: author.email.clone() };
            match fake::create_file(domain, env, &found.full, branch, path, content, message, signature, by) {
                Ok(commit) => Reply::Document(Box::new(Document::CreatedFile { commit: object(commit) })),
                Err(error) => refused(&error),
            }
        }
        _ => Reply::Status(404),
    }
}

/// A repository in the organization, with the organization's owner for its account.
fn make(domain: &mut fake::Domain, config: &fake::Config, org: &[u8], name: &[u8]) -> Reply {
    let Some(found) = domain.org(org) else { return Reply::Status(404) };
    let owner = found.owner;
    let full = bytes::concat(&[org, b"/", name]);
    if domain.repository_id(&full).is_some() {
        return Reply::Status(409);
    }
    let Some(id) = free_id(domain) else { return Reply::Status(503) };
    if let Err(error) = fake::create_repository(domain, config, id, &full, name, owner) {
        return refused(&error);
    }
    Reply::Document(Box::new(Document::CreatedRepository(forgejo_document::CreatedRepository {
        id: u64::from(id),
        full_name: full.clone(),
        default_branch: bytes::copy_of(b"main"),
        clone_url: bytes::concat(&[HTML, &full, b".git"]),
        ssh_url: bytes::concat(&[b"ssh://git@forgejo.invalid/", &full, b".git"]),
    })))
}

/// The lowest forge id no repository has.
#[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
fn free_id(domain: &fake::Domain) -> Option<u32> {
    for id in 1..=u32::MAX {
        if domain.repository_name(id).is_none() {
            return Some(id);
        }
    }
    None
}

/// The account of the repository's owner: the organization's owner, or the user.
fn account(domain: &fake::Domain, at: &Repo) -> Option<u64> {
    match domain.org(&at.owner) {
        Some(org) => Some(org.owner),
        #[expect(clippy::manual_map, reason = "step code matches instead of using closures")]
        None => match domain.user_named(&at.owner) {
            Some(user) => Some(user.id),
            None => None,
        },
    }
}

fn object(commit: u64) -> ObjectId {
    ObjectId { format: ObjectFormat::Sha1, bytes: fake::commit_bytes(commit) }
}
