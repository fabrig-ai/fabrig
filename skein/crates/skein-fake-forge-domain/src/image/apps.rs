//! GitHub's Apps and installations in the fake forge's image: the limits and
//! the tables, not the news.
use super::{
    Refusal,
    codec::{Sink, bytes, count, flag, require, u8, u32, u64},
};
use crate::Domain;
use crate::apps::{Access, Account, App, Apps, Installation, Limits, Reach};
use alloc::boxed::Box;
use skein_lib::{List, Reader};

pub(super) const SECTION: &[u8; 8] = b"GHAPPS01";

pub(super) fn put(out: &mut Sink, domain: &Domain) {
    let Some(apps) = &domain.apps else { return };
    out.put(SECTION);
    let limits = &apps.limits;
    for limit in [
        limits.accounts,
        limits.apps,
        limits.installations,
        limits.listed,
        limits.news,
        limits.permissions,
        limits.name_bytes,
    ] {
        out.u32(limit);
    }
    out.u64(apps.tables.installed);
    out.u32(apps.tables.accounts.len());
    for (_, account) in &apps.tables.accounts {
        out.u64(account.id);
        out.bytes(&account.login);
        out.flag(account.organization);
    }
    out.u32(apps.tables.apps.len());
    for (_, app) in &apps.tables.apps {
        out.u64(app.id);
        out.bytes(&app.slug);
        out.u64(app.owner);
        out.u64(app.bot);
        out.len(app.permissions.len());
        for (name, access) in &app.permissions {
            out.bytes(name);
            out.u8(match access {
                Access::Read => 0,
                Access::Write => 1,
                Access::Admin => 2,
            });
        }
        names(out, &app.events);
        out.flag(app.hook.is_some());
        if let Some(hook) = &app.hook {
            out.bytes(hook);
        }
        out.flag(app.key_revoked);
    }
    out.u32(apps.tables.installations.len());
    for (_, installation) in &apps.tables.installations {
        out.u64(installation.id);
        out.u64(installation.app);
        out.u64(installation.account);
        match &installation.reach {
            Reach::All => out.u8(0),
            Reach::Listed(listed) => {
                out.u8(1);
                out.len(listed.len());
                for repository in listed {
                    out.u32(*repository);
                }
            }
        }
        out.flag(installation.suspended);
        names(out, &installation.withheld);
    }
}

fn names(out: &mut Sink, names: &[Box<[u8]>]) {
    out.len(names.len());
    for name in names {
        out.bytes(name);
    }
}

fn get_names(input: &mut Reader<'_>, limits: &Limits, what: &'static str) -> Result<Box<[Box<[u8]>]>, Refusal> {
    let total = count(input, limits.permissions, what)?;
    let mut list = List::with_capacity(total);
    for _ in 0..total {
        list.push(bytes(input, limits.name_bytes, what)?).expect("counted names");
    }
    Ok(list.into_boxed())
}

pub(super) fn get(input: &mut Reader<'_>, domain: &mut Domain) -> Result<(), Refusal> {
    if input.is_empty() {
        return Ok(());
    }
    require(input.bytes(8) == Some(SECTION.as_slice()), "trailing bytes")?;
    let limits = Limits {
        accounts: u32(input)?,
        apps: u32(input)?,
        installations: u32(input)?,
        listed: u32(input)?,
        news: u32(input)?,
        permissions: u32(input)?,
        name_bytes: u32(input)?,
    };
    let mut apps = Apps::new(limits);
    apps.tables.installed = u64(input)?;
    let mut expected = 0u64;
    for _ in 0..count(input, limits.accounts, "accounts")? {
        expected = expected.checked_add(1).expect("bounded accounts");
        let id = u64(input)?;
        require(id == expected, "account id")?;
        let login = bytes(input, limits.name_bytes, "login")?;
        let organization = flag(input)?;
        apps.tables.accounts.insert(id, Account { id, login, organization }).expect("bounded accounts");
    }
    let mut expected = 0u64;
    for _ in 0..count(input, limits.apps, "apps")? {
        expected = expected.checked_add(1).expect("bounded apps");
        let id = u64(input)?;
        require(id == expected, "app id")?;
        let slug = bytes(input, limits.name_bytes, "slug")?;
        let owner = u64(input)?;
        require(apps.tables.accounts.contains_key(&owner), "app owner")?;
        let bot = u64(input)?;
        let total = count(input, limits.permissions, "permissions")?;
        let mut permissions = List::with_capacity(total);
        for _ in 0..total {
            let name = bytes(input, limits.name_bytes, "permission")?;
            let access = match u8(input)? {
                0 => Access::Read,
                1 => Access::Write,
                2 => Access::Admin,
                _tag => return Err(Refusal::Malformed("access")),
            };
            permissions.push((name, access)).expect("counted permissions");
        }
        let events = get_names(input, &limits, "events")?;
        let hook = if flag(input)? { Some(bytes(input, limits.name_bytes, "hook")?) } else { None };
        let key_revoked = flag(input)?;
        let app = App { id, slug, owner, bot, permissions: permissions.into_boxed(), events, hook, key_revoked };
        apps.tables.apps.insert(id, app).expect("bounded apps");
    }
    let mut previous = 0u64;
    for _ in 0..count(input, limits.installations, "installations")? {
        let id = u64(input)?;
        require(id > previous && id <= apps.tables.installed, "installation id")?;
        previous = id;
        let app = u64(input)?;
        let account = u64(input)?;
        require(apps.tables.apps.contains_key(&app), "installation app")?;
        require(apps.tables.accounts.contains_key(&account), "installation account")?;
        let reach = match u8(input)? {
            0 => Reach::All,
            1 => {
                let total = count(input, limits.listed, "reach")?;
                let mut listed = List::with_capacity(total);
                for _ in 0..total {
                    listed.push(u32(input)?).expect("counted repositories");
                }
                Reach::Listed(listed.into_boxed())
            }
            _tag => return Err(Refusal::Malformed("reach")),
        };
        let suspended = flag(input)?;
        let withheld = get_names(input, &limits, "withheld")?;
        let installation = Installation { id, app, account, reach, suspended, withheld };
        apps.tables.installations.insert(id, installation).expect("bounded installations");
    }
    domain.apps = Some(apps);
    Ok(())
}
