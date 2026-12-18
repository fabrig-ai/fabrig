//! A Forgejo's users and their access tokens, played inside the forge.
//!
//! A user has an id from the table's own counter, a unique login and may be
//! an administrator. A token belongs to a user and is known by the sha256 of
//! its secret: the secret itself is never kept, so a call that presents one
//! finds its user by the digest and a revoked secret finds none.
//!
//! A world sets this up with free functions, which are not observed; each
//! refused change leaves everything as it was.

use alloc::boxed::Box;

use skein_lib::{Map, sha256};

use crate::api::{Error, What};
use crate::domain::Domain;
use crate::store::fits;

/// How much of the users a forge holds. `name_bytes` bounds each login and
/// token name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub users: u32,
    pub tokens: u32,
    pub name_bytes: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct User {
    pub id: u64,
    pub login: Box<[u8]>,
    pub admin: bool,
}

/// What is kept of an access token: whose it is and what it is called.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Token {
    pub user: u64,
    pub name: Box<[u8]>,
}

/// The forge's users, once enabled.
#[derive(Debug)]
pub struct Users {
    pub(crate) limits: Limits,
    pub(crate) by_id: Map<u64, User>,
    /// The sha256 of each secret, with its token.
    pub(crate) tokens: Map<[u8; 32], Token>,
}

impl Users {
    pub(crate) fn new(limits: Limits) -> Users {
        Users { limits, by_id: Map::with_capacity(limits.users), tokens: Map::with_capacity(limits.tokens) }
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

/// Adds a user and returns its id, from 1.
///
/// # Errors
/// `Exists` for a login already taken; `TooLarge` for a long one; `Full` past
/// the limits or before `enable`.
pub fn user(domain: &mut Domain, login: &[u8], admin: bool) -> Result<u64, Error> {
    let users = users_mut(domain)?;
    fits(login, users.limits.name_bytes)?;
    for (_, kept) in &users.by_id {
        if kept.login.as_ref() == login {
            return Err(Error::Exists);
        }
    }
    if users.by_id.len() >= users.limits.users {
        return Err(Error::Full);
    }
    let id = match users.by_id.last() {
        Some((last, _)) => last.checked_add(1).expect("ids fit"),
        None => 1,
    };
    users.by_id.insert(id, User { id, login: Box::from(login), admin }).expect("room checked");
    Ok(id)
}

/// Gives `user` an access token with this secret, of which only the digest
/// is kept.
///
/// # Errors
/// `Missing` for an unknown user; `Exists` for a secret already held;
/// `TooLarge` for a long name; `Full` past the limits or before `enable`.
pub fn token(domain: &mut Domain, user: u64, name: &[u8], secret: &[u8]) -> Result<(), Error> {
    let users = users_mut(domain)?;
    if !users.by_id.contains_key(&user) {
        return Err(Error::Missing(What::Account));
    }
    fits(name, users.limits.name_bytes)?;
    let digest = sha256::digest(secret);
    if users.tokens.contains_key(&digest) {
        return Err(Error::Exists);
    }
    if users.tokens.len() >= users.limits.tokens {
        return Err(Error::Full);
    }
    users.tokens.insert(digest, Token { user, name: Box::from(name) }).expect("room checked");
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

fn users_mut(domain: &mut Domain) -> Result<&mut Users, Error> {
    domain.users.as_mut().ok_or(Error::Full)
}
