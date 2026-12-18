//! A Forgejo's users, their access tokens and its organizations, played
//! inside the forge.
//!
//! A user has an id from the table's own counter, a unique login, an email and
//! a full name, and may be an administrator. A token belongs to a user, has an
//! id and a name unique among its user's, and is known by the sha256 of its
//! secret: the secret itself is never kept, so a call that presents one finds
//! its user by the digest and a revoked secret finds none. An organization has
//! an id, a name no user or organization shares, and an owner. A repository
//! hook has an id from its own counter, the repository it is on by its forge
//! id, the sha256 of its secret, its url, its events and whether it is active;
//! the room for hooks is the limit of `tokens`.
//!
//! A world sets this up with free functions, which are not observed; each
//! refused change leaves everything as it was.

use alloc::boxed::Box;

use skein_lib::{List, Map, sha256};

use crate::api::{Error, What};
use crate::domain::Domain;
use crate::store::fits;

/// How much of the users a forge holds. `name_bytes` bounds each login, email,
/// full name, token name and organization name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub users: u32,
    pub tokens: u32,
    pub orgs: u32,
    pub name_bytes: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct User {
    pub id: u64,
    pub login: Box<[u8]>,
    pub admin: bool,
    pub email: Box<[u8]>,
    pub full_name: Box<[u8]>,
}

/// What is kept of an access token: whose it is and what it is called.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Token {
    pub id: u64,
    pub user: u64,
    pub name: Box<[u8]>,
}

/// An organization and the user who owns it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Org {
    pub id: u64,
    pub name: Box<[u8]>,
    pub owner: u64,
}

/// The forge's users, once enabled.
#[derive(Debug)]
pub struct Users {
    pub(crate) limits: Limits,
    pub(crate) by_id: Map<u64, User>,
    /// The sha256 of each secret, with its token.
    pub(crate) tokens: Map<[u8; 32], Token>,
    /// The id the next token gets; ids are never reused.
    pub(crate) next_token: u64,
    pub(crate) orgs: Map<u64, Org>,
    /// The repository hooks, by id.
    pub(crate) hooks: Map<u64, RepoHook>,
    /// The id the next hook gets; ids are never reused.
    pub(crate) next_hook: u64,
}

/// A hook on a repository: where it calls, what it hears of, and the digest of its secret.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RepoHook {
    pub id: u64,
    /// The repository's forge id.
    pub repository: u32,
    pub url: Box<[u8]>,
    /// The sha256 of the secret, which is not kept.
    pub secret: [u8; 32],
    pub events: Box<[Box<[u8]>]>,
    pub active: bool,
}

/// The most bytes of a hook's url or an event's name.
pub const HOOK_BYTES: u32 = 1024;

impl Users {
    pub(crate) fn new(limits: Limits) -> Users {
        Users {
            limits,
            by_id: Map::with_capacity(limits.users),
            tokens: Map::with_capacity(limits.tokens),
            next_token: 1,
            orgs: Map::with_capacity(limits.orgs),
            hooks: Map::with_capacity(limits.tokens),
            next_hook: 1,
        }
    }
}

impl Domain {
    #[must_use]
    pub fn user(&self, id: u64) -> Option<&User> {
        self.users.as_ref()?.by_id.get(&id)
    }

    /// The id of the user whose token has this secret.
    #[must_use]
    pub fn token_user(&self, secret: &[u8]) -> Option<u64> {
        let token = self.users.as_ref()?.tokens.get(&sha256::digest(secret))?;
        Some(token.user)
    }

    /// The id of the token with this secret.
    #[must_use]
    pub fn token_id(&self, secret: &[u8]) -> Option<u64> {
        let token = self.users.as_ref()?.tokens.get(&sha256::digest(secret))?;
        Some(token.id)
    }

    /// The user with this login.
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
    pub fn user_named(&self, login: &[u8]) -> Option<&User> {
        let users = self.users.as_ref()?;
        for (_, user) in &users.by_id {
            if user.login.as_ref() == login {
                return Some(user);
            }
        }
        None
    }

    /// The ids and names of the user's tokens, oldest first.
    #[must_use]
    pub fn tokens_of(&self, user: u64) -> Box<[(u64, Box<[u8]>)]> {
        let mut found = Map::uncapped();
        if let Some(users) = &self.users {
            for (_, token) in &users.tokens {
                if token.user == user {
                    found.insert(token.id, token.name.clone()).expect("uncapped");
                }
            }
        }
        let mut named = List::uncapped();
        for (id, name) in &found {
            named.push((*id, name.clone())).expect("uncapped");
        }
        named.into_boxed()
    }

    /// The hooks of the repository with this forge id, oldest first.
    #[must_use]
    pub fn repository_hooks(&self, repository: u32) -> Box<[RepoHook]> {
        let mut found = List::uncapped();
        if let Some(users) = &self.users {
            for (_, hook) in &users.hooks {
                if hook.repository == repository {
                    found.push(hook.clone()).expect("uncapped");
                }
            }
        }
        found.into_boxed()
    }

    /// The organization with this name.
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
    pub fn org(&self, name: &[u8]) -> Option<&Org> {
        let users = self.users.as_ref()?;
        for (_, org) in &users.orgs {
            if org.name.as_ref() == name {
                return Some(org);
            }
        }
        None
    }
}

/// Turns users on, once.
///
/// # Errors
/// `Exists` when they are already on.
pub fn enable(domain: &mut Domain, limits: Limits) -> Result<(), Error> {
    if domain.users.is_some() {
        return Err(Error::Exists);
    }
    domain.users = Some(Users::new(limits));
    Ok(())
}

/// Adds a user with no email or full name and returns its id, from 1.
///
/// # Errors
/// As [`user_full`].
pub fn user(domain: &mut Domain, login: &[u8], admin: bool) -> Result<u64, Error> {
    user_full(domain, login, admin, b"", b"")
}

/// Adds a user with what `CreateUser` sets and returns its id, from 1.
///
/// # Errors
/// `Exists` for a login already taken by a user or an organization; `TooLarge`
/// for a long login, email or full name; `Full` past the limits or before
/// `enable`.
pub fn user_full(domain: &mut Domain, login: &[u8], admin: bool, email: &[u8], full_name: &[u8]) -> Result<u64, Error> {
    let users = users_mut(domain)?;
    for text in [login, email, full_name] {
        fits(text, users.limits.name_bytes)?;
    }
    if name_taken(users, login) {
        return Err(Error::Exists);
    }
    if users.by_id.len() >= users.limits.users {
        return Err(Error::Full);
    }
    let id = match users.by_id.last() {
        Some((last, _)) => last.checked_add(1).expect("ids fit"),
        None => 1,
    };
    let user = User { id, login: Box::from(login), admin, email: Box::from(email), full_name: Box::from(full_name) };
    users.by_id.insert(id, user).expect("room checked");
    Ok(id)
}

fn name_taken(users: &Users, name: &[u8]) -> bool {
    let mut taken = false;
    for (_, kept) in &users.by_id {
        taken |= kept.login.as_ref() == name;
    }
    for (_, kept) in &users.orgs {
        taken |= kept.name.as_ref() == name;
    }
    taken
}

/// Adds an organization owned by the user `owner` and returns its id, from 1.
///
/// # Errors
/// `Missing` for an unknown owner; `Exists` for a name a user or an
/// organization has; `TooLarge` for a long name; `Full` past the limits or
/// before `enable`.
pub fn org(domain: &mut Domain, name: &[u8], owner: u64) -> Result<u64, Error> {
    let users = users_mut(domain)?;
    if !users.by_id.contains_key(&owner) {
        return Err(Error::Missing(What::Account));
    }
    fits(name, users.limits.name_bytes)?;
    if name_taken(users, name) {
        return Err(Error::Exists);
    }
    if users.orgs.len() >= users.limits.orgs {
        return Err(Error::Full);
    }
    let id = match users.orgs.last() {
        Some((last, _)) => last.checked_add(1).expect("ids fit"),
        None => 1,
    };
    users.orgs.insert(id, Org { id, name: Box::from(name), owner }).expect("room checked");
    Ok(id)
}

/// Gives `user` an access token with this secret, of which only the digest
/// is kept.
///
/// # Errors
/// `Missing` for an unknown user; `Exists` for a secret already held or a name
/// the user's tokens have; `TooLarge` for a long name; `Full` past the limits or before `enable`.
pub fn token(domain: &mut Domain, user: u64, name: &[u8], secret: &[u8]) -> Result<(), Error> {
    let users = users_mut(domain)?;
    if !users.by_id.contains_key(&user) {
        return Err(Error::Missing(What::Account));
    }
    fits(name, users.limits.name_bytes)?;
    let digest = sha256::digest(secret);
    if users.tokens.contains_key(&digest) || named(users, user, name).is_some() {
        return Err(Error::Exists);
    }
    if users.tokens.len() >= users.limits.tokens {
        return Err(Error::Full);
    }
    let id = users.next_token;
    users.next_token = id.checked_add(1).expect("ids fit");
    users.tokens.insert(digest, Token { id, user, name: Box::from(name) }).expect("room checked");
    Ok(())
}

/// The digest of the user's token of this name.
fn named(users: &Users, user: u64, name: &[u8]) -> Option<[u8; 32]> {
    for (digest, token) in &users.tokens {
        if token.user == user && token.name.as_ref() == name {
            return Some(*digest);
        }
    }
    None
}

/// Deletes the user's token of this name; one not held stays unknown.
///
/// # Errors
/// `Full` before `enable`.
pub fn delete_token(domain: &mut Domain, user: u64, name: &[u8]) -> Result<(), Error> {
    let users = users_mut(domain)?;
    if let Some(digest) = named(users, user, name) {
        users.tokens.remove(&digest);
    }
    Ok(())
}

/// Revokes the token with this secret; one not held stays unknown.
///
/// # Errors
/// `Full` before `enable`.
pub fn revoke(domain: &mut Domain, secret: &[u8]) -> Result<(), Error> {
    users_mut(domain)?.tokens.remove(&sha256::digest(secret));
    Ok(())
}

/// Puts a hook on the repository with this forge id and returns its id, from 1. Of the secret only
/// the digest is kept.
///
/// # Errors
/// `Missing` for an unknown repository; `TooLarge` for a long url or event; `Full` past the limits
/// or before `enable`.
pub fn repository_hook(
    domain: &mut Domain,
    repository: u32,
    url: &[u8],
    secret: &[u8],
    events: &[Box<[u8]>],
    active: bool,
) -> Result<u64, Error> {
    if domain.repository_name(repository).is_none() {
        return Err(Error::Missing(What::Repository));
    }
    let users = users_mut(domain)?;
    fits(url, HOOK_BYTES)?;
    for event in events {
        fits(event, HOOK_BYTES)?;
    }
    if users.hooks.len() >= users.limits.tokens {
        return Err(Error::Full);
    }
    let id = users.next_hook;
    users.next_hook = id.checked_add(1).expect("ids fit");
    let hook =
        RepoHook { id, repository, url: Box::from(url), secret: sha256::digest(secret), events: events.into(), active };
    users.hooks.insert(id, hook).expect("room checked");
    Ok(id)
}

/// Deletes the hook of the repository with this id.
///
/// # Errors
/// `Missing` for a hook the repository does not have; `Full` before `enable`.
pub fn delete_repository_hook(domain: &mut Domain, repository: u32, id: u64) -> Result<(), Error> {
    let users = users_mut(domain)?;
    match users.hooks.get(&id) {
        Some(hook) if hook.repository == repository => {
            users.hooks.remove(&id);
            Ok(())
        }
        Some(_) | None => Err(Error::Missing(What::Repository)),
    }
}

fn users_mut(domain: &mut Domain) -> Result<&mut Users, Error> {
    domain.users.as_mut().ok_or(Error::Full)
}
