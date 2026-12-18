//! What a Forgejo answers Copy's `Migrate` and `DeleteRepository`, over the domain's own
//! repositories: the source an address names is the domain's repository at the address's path
//! (`https://host/owner/name` is `owner/name`), copied whole through the domain's copy, so later
//! calls see the same branches, commits and files. A source the domain does not have is what
//! Forgejo answers for one it cannot reach: 422, with an empty repository left at the name.
//!
//! The copy belongs to the organization's owner, as a created repository does.
use crate::{
    replies::refused,
    repositories::{HTML, at_path},
};
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, users};
use skein_forge::forgejo::{
    document::{self as forgejo_document, Document},
    request::{Repo, Request},
};
use skein_forge_setup::plan::Reply;
use skein_lib::{Env, bytes};

/// The answer to one of Copy's requests; any other has no route.
#[expect(clippy::wildcard_enum_match_arm, reason = "Copy sends these requests; the rest are no route")]
pub(crate) fn answer(
    domain: &mut fake::Domain,
    env: &Env<fake::Config>,
    caller: &users::User,
    request: &Request,
) -> Reply {
    match request {
        Request::Migrate { at, from } => migrate(domain, env, at, from),
        Request::DeleteRepository { at } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            let Some(id) = domain.repository_id(&found.full) else { return Reply::Status(404) };
            for hook in &domain.repository_hooks(id) {
                if let Err(error) = users::delete_repository_hook(domain, id, hook.id) {
                    return refused(&error);
                }
            }
            match fake::delete_repository(domain, &found.full) {
                Ok(()) => Reply::Empty,
                Err(error) => refused(&error),
            }
        }
        _ => Reply::Status(404),
    }
}

fn migrate(domain: &mut fake::Domain, env: &Env<fake::Config>, at: &Repo, from: &[u8]) -> Reply {
    let Some(found) = domain.org(&at.owner) else { return Reply::Status(404) };
    let account = found.owner;
    let full = bytes::concat(&[&at.owner, b"/", &at.name]);
    if domain.repository_id(&full).is_some() {
        return Reply::Status(409);
    }
    let source = match path(from) {
        Some(path) if domain.repository_id(path).is_some() => Some(path),
        Some(_) | None => None,
    };
    let Some(source) = source else {
        return match fake::create_empty_repository(domain, &env.limits, &full, account) {
            Ok(()) => Reply::Status(422),
            Err(error) => refused(&error),
        };
    };
    let id = match fake::copy_repository(domain, env, source, &at.owner, &at.name, account) {
        Ok(id) => id,
        Err(error) => return refused(&error),
    };
    let Ok(metadata) = domain.metadata(&full) else { return Reply::Status(500) };
    Reply::Document(Box::new(Document::CreatedRepository(forgejo_document::CreatedRepository {
        id: u64::from(id),
        full_name: full.clone(),
        default_branch: metadata.default_branch,
        clone_url: bytes::concat(&[HTML, &full, b".git"]),
        ssh_url: bytes::concat(&[b"ssh://git@forgejo.invalid/", &full, b".git"]),
    })))
}

/// The path of an address, `owner/name`, after its host.
fn path(address: &[u8]) -> Option<&[u8]> {
    let tail = address.strip_prefix(b"https://")?;
    let slash = bytes::find(tail, b"/")?;
    tail.get(slash.checked_add(1)?..)
}
