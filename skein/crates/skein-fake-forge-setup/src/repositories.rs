//! What a Forgejo answers about a repository and its access, read from and written to the
//! domain's own repositories, their permission maps and the hooks the domain keeps for them.
//!
//! A repository is the domain's `owner/name`, with the forge id the domain gives it. The
//! collaborators are its permission map, by the domain id of each user. An administrator sees
//! every repository and a plain user the ones it can read; the rest are 404. Whoever may see a
//! repository but not administer it is refused 403 for its hooks and its grants.
use crate::replies::{DEFAULT_ITEMS, MAX_ITEMS, refused};
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, api::Permission, users};
use skein_forge::forgejo::{
    document::{self as forgejo_document, MergeStyle},
    id::ObjectFormat,
    request::{Grant, Page, Repo, Request},
};
use skein_forge_setup::plan::Reply;
use skein_lib::{List, bytes, usize_of};

/// Where the fake Forgejo says its repositories are.
pub(crate) const HTML: &[u8] = b"https://forgejo.invalid/";

/// A repository the caller may see: its forge id, its name and what the caller holds on it.
pub(crate) struct Seen {
    id: u32,
    pub(crate) full: Box<[u8]>,
    held: Permission,
}
impl Seen {
    fn admin(&self, caller: &users::User) -> bool {
        caller.admin || self.held == Permission::Admin
    }
}

fn seen(domain: &fake::Domain, caller: &users::User, full: &[u8]) -> Option<Seen> {
    let id = domain.repository_id(full)?;
    let held = domain.permission(full, caller.id).ok()?;
    if caller.admin || held >= Permission::Read { Some(Seen { id, full: full.into(), held }) } else { None }
}

pub(crate) fn at_path(domain: &fake::Domain, caller: &users::User, at: &Repo) -> Option<Seen> {
    seen(domain, caller, &bytes::concat(&[&at.owner, b"/", &at.name]))
}

/// The answer to one of the access walk's requests; any other has no route.
#[expect(clippy::wildcard_enum_match_arm, reason = "the access walk sends these requests; the rest are no route")]
pub(crate) fn answer(domain: &mut fake::Domain, caller: &users::User, request: &Request) -> Reply {
    match request {
        Request::Repository { at } => match at_path(domain, caller, at) {
            Some(found) => repository_reply(domain, &found),
            None => Reply::Status(404),
        },
        Request::RepositoryById { id } => {
            let name = match u32::try_from(*id) {
                Ok(id) => domain.repository_name(id),
                Err(_) => None,
            };
            let found = match name {
                Some(full) => seen(domain, caller, full),
                None => None,
            };
            match found {
                Some(found) => repository_reply(domain, &found),
                None => Reply::Status(404),
            }
        }
        Request::Permission { at, login } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            let Some(user) = domain.user_named(login).cloned() else { return Reply::Status(404) };
            if !found.admin(caller) && caller.id != user.id {
                return Reply::Status(403);
            }
            let held = domain.permission(&found.full, user.id).unwrap_or(Permission::None);
            let owner = match bytes::find(&found.full, b"/") {
                Some(slash) => found.full.get(..slash),
                None => None,
            };
            let permission =
                if owner == Some(user.login.as_ref()) { forgejo_document::Permission::Owner } else { shown(held) };
            Reply::Document(Box::new(forgejo_document::Document::Permission(
                forgejo_document::CollaboratorPermission { permission, user: user_of(&user) },
            )))
        }
        Request::AddCollaborator { at, login, permission } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            if !found.admin(caller) {
                return Reply::Status(403);
            }
            let Some(user) = domain.user_named(login).cloned() else { return Reply::Status(404) };
            match domain.can_grant(&found.full, user.id) {
                Ok(true) => {
                    let held = match permission {
                        Grant::Read => Permission::Read,
                        Grant::Write => Permission::Write,
                        Grant::Admin => Permission::Admin,
                    };
                    fake::grant(domain, &found.full, user.id, held);
                    Reply::Empty
                }
                Ok(false) => Reply::Status(503),
                Err(_) => Reply::Status(404),
            }
        }
        Request::RepoHooks { at, page } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            if !found.admin(caller) {
                return Reply::Status(403);
            }
            hooks_reply(domain, found.id, *page)
        }
        Request::CreateRepoHook { at, hook } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            if !found.admin(caller) {
                return Reply::Status(403);
            }
            match users::repository_hook(domain, found.id, &hook.url, hook.secret.expose(), &hook.events, hook.active) {
                Ok(id) => {
                    for kept in &domain.repository_hooks(found.id) {
                        if kept.id == id {
                            return Reply::Document(Box::new(forgejo_document::Document::Hook(hook_of(kept))));
                        }
                    }
                    Reply::Status(500)
                }
                Err(error) => refused(&error),
            }
        }
        Request::DeleteRepoHook { at, id } => {
            let Some(found) = at_path(domain, caller, at) else { return Reply::Status(404) };
            if !found.admin(caller) {
                return Reply::Status(403);
            }
            match users::delete_repository_hook(domain, found.id, *id) {
                Ok(()) => Reply::Empty,
                Err(error) => refused(&error),
            }
        }
        _ => Reply::Status(404),
    }
}

fn repository_reply(domain: &fake::Domain, found: &Seen) -> Reply {
    let Ok(metadata) = domain.metadata(&found.full) else { return Reply::Status(404) };
    let slash = bytes::find(&found.full, b"/").unwrap_or(0);
    let (login, name) =
        (found.full.get(..slash).unwrap_or_default(), found.full.get(slash.saturating_add(1)..).unwrap_or_default());
    let owner = match domain.user_named(login) {
        Some(user) => user_of(user),
        None => {
            let id = match domain.org(login) {
                Some(org) => org.id,
                None => 0,
            };
            forgejo_document::User { id, login: login.into(), is_admin: false, full_name: Box::default() }
        }
    };
    Reply::Document(Box::new(forgejo_document::Document::Repository(forgejo_document::Repository {
        id: u64::from(found.id),
        owner,
        name: name.into(),
        object_format: ObjectFormat::Sha1,
        default_branch: metadata.default_branch,
        default_merge_style: MergeStyle::Squash,
        allow_merge_commits: true,
        allow_squash_merge: true,
        allow_rebase: true,
        html_url: bytes::concat(&[HTML, &found.full]),
    })))
}

fn hooks_reply(domain: &fake::Domain, repository: u32, page: Page) -> Reply {
    let size = page.limit.unwrap_or(DEFAULT_ITEMS).clamp(1, MAX_ITEMS);
    let skip = usize_of(page.page.unwrap_or(1).max(1).saturating_sub(1)).saturating_mul(usize_of(size));
    let mut rows = List::with_capacity(size);
    for kept in domain.repository_hooks(repository).iter().skip(skip).take(usize_of(size)) {
        rows.push(forgejo_document::Row::Hook(hook_of(kept))).expect("a page");
    }
    Reply::Rows(rows.into_boxed())
}

fn hook_of(hook: &users::RepoHook) -> forgejo_document::Hook {
    forgejo_document::Hook { id: hook.id, url: hook.url.clone(), events: hook.events.clone(), active: hook.active }
}

fn user_of(user: &users::User) -> forgejo_document::User {
    forgejo_document::User {
        id: user.id,
        login: user.login.clone(),
        is_admin: user.admin,
        full_name: user.full_name.clone(),
    }
}

/// The permission as Forgejo's collaborator document says it.
const fn shown(held: Permission) -> forgejo_document::Permission {
    match held {
        Permission::None => forgejo_document::Permission::None,
        Permission::Read => forgejo_document::Permission::Read,
        Permission::Write => forgejo_document::Permission::Write,
        Permission::Admin => forgejo_document::Permission::Admin,
    }
}
