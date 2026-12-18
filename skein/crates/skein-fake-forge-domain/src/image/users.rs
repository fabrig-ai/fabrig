//! A Forgejo's users, the digests of their tokens and its organizations in
//! the fake forge's image, written once users are enabled. A token's secret is
//! not kept.
use super::{
    Refusal,
    codec::{Sink, bytes, count, flag, require, u32, u64},
};
use crate::Domain;
use crate::users::{Limits, Org, Token, User, Users};
use skein_lib::Reader;

pub(super) const SECTION: &[u8; 8] = b"FJUSERS2";

pub(super) fn put(out: &mut Sink, domain: &Domain) {
    let Some(users) = &domain.users else { return };
    out.put(SECTION);
    for limit in [users.limits.users, users.limits.tokens, users.limits.orgs, users.limits.name_bytes] {
        out.u32(limit);
    }
    out.u32(users.by_id.len());
    for (_, user) in &users.by_id {
        out.u64(user.id);
        out.bytes(&user.login);
        out.flag(user.admin);
        out.bytes(&user.email);
        out.bytes(&user.full_name);
    }
    out.u64(users.next_token);
    out.u32(users.tokens.len());
    for (digest, token) in &users.tokens {
        out.put(digest);
        out.u64(token.id);
        out.u64(token.user);
        out.bytes(&token.name);
    }
    out.u32(users.orgs.len());
    for (_, org) in &users.orgs {
        out.u64(org.id);
        out.bytes(&org.name);
        out.u64(org.owner);
    }
}

/// Reads the section after its tag.
pub(super) fn get(input: &mut Reader<'_>, domain: &mut Domain) -> Result<(), Refusal> {
    let limits = Limits { users: u32(input)?, tokens: u32(input)?, orgs: u32(input)?, name_bytes: u32(input)? };
    let mut users = Users::new(limits);
    let mut previous = 0u64;
    for _ in 0..count(input, limits.users, "users")? {
        let id = u64(input)?;
        require(id > previous, "user id")?;
        previous = id;
        let login = bytes(input, limits.name_bytes, "login")?;
        let mut taken = false;
        for (_, kept) in &users.by_id {
            taken |= kept.login == login;
        }
        require(!taken, "user login")?;
        let admin = flag(input)?;
        let email = bytes(input, limits.name_bytes, "email")?;
        let full_name = bytes(input, limits.name_bytes, "full name")?;
        users.by_id.insert(id, User { id, login, admin, email, full_name }).expect("bounded users");
    }
    users.next_token = u64(input)?;
    require(users.next_token > 0, "token id")?;
    for _ in 0..count(input, limits.tokens, "tokens")? {
        let digest: [u8; 32] = input.bytes(32).ok_or(Refusal::Malformed("digest"))?.try_into().expect("32 bytes");
        let id = u64(input)?;
        require(id > 0 && id < users.next_token, "token id")?;
        let user = u64(input)?;
        require(users.by_id.contains_key(&user), "token user")?;
        let name = bytes(input, limits.name_bytes, "token name")?;
        let mut repeated = false;
        for (_, kept) in &users.tokens {
            repeated |= kept.id == id || (kept.user == user && kept.name == name);
        }
        require(!repeated, "token name")?;
        let fresh = users.tokens.insert(digest, Token { id, user, name }).expect("bounded tokens");
        require(fresh.is_none(), "token digest")?;
    }
    let mut previous = 0u64;
    for _ in 0..count(input, limits.orgs, "orgs")? {
        let id = u64(input)?;
        require(id > previous, "org id")?;
        previous = id;
        let name = bytes(input, limits.name_bytes, "org name")?;
        let owner = u64(input)?;
        require(users.by_id.contains_key(&owner), "org owner")?;
        let mut taken = false;
        for (_, kept) in &users.by_id {
            taken |= kept.login == name;
        }
        for (_, kept) in &users.orgs {
            taken |= kept.name == name;
        }
        require(!taken, "org name")?;
        users.orgs.insert(id, Org { id, name, owner }).expect("bounded orgs");
    }
    domain.users = Some(users);
    Ok(())
}
