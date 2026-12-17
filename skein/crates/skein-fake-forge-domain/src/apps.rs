//! GitHub's Apps and their installations, played inside the forge.
//!
//! An account owns Apps and has them installed; an installation reaches all
//! of the account's repositories or a listed few, can be suspended, and has
//! permissions withheld from it. What an installation lets its App's bot do
//! is stored: after every change the bot holds, in each repository's own
//! permission map, what its App's `contents` grant gives on each repository
//! an unsuspended installation reaches, and nothing elsewhere. Calls then
//! check it as they check any user's permission.
//!
//! A world sets this up with free functions, which are not observed; each
//! refused change leaves everything as it was. What the installations tell
//! their Apps is queued as [`News`], for a world to deliver as it likes.
//!
//! The grants this keeps are exact: a bot user holds on a repository what
//! its Apps' installations give it and no other permission. A repository
//! added after an installation is picked up by the next change.

use alloc::boxed::Box;

use skein_lib::{List, Map, Queue};

use crate::api::{Error, Permission, What};
use crate::domain::Domain;
use crate::store::{Repository, fits};

/// How much of Apps a forge holds. `permissions` also bounds an App's events
/// and an installation's withheld permissions; `name_bytes` bounds each login,
/// slug, permission, event and hook.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub accounts: u32,
    pub apps: u32,
    pub installations: u32,
    /// Repositories a listed reach names.
    pub listed: u32,
    /// News waiting to be popped.
    pub news: u32,
    pub permissions: u32,
    pub name_bytes: u32,
}

/// What a permission lets an App do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Access {
    Read,
    Write,
    Admin,
}

/// A user or an organization that owns Apps and has them installed.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Account {
    pub id: u64,
    pub login: Box<[u8]>,
    pub organization: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct App {
    pub id: u64,
    pub slug: Box<[u8]>,
    /// The account that owns it.
    pub owner: u64,
    /// The domain user it acts as.
    pub bot: u64,
    pub permissions: Box<[(Box<[u8]>, Access)]>,
    pub events: Box<[Box<[u8]>]>,
    pub hook: Option<Box<[u8]>>,
    pub key_revoked: bool,
}

/// The repositories an installation reaches, by their forge ids.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Reach {
    All,
    Listed(Box<[u32]>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Installation {
    pub id: u64,
    pub app: u64,
    pub account: u64,
    pub reach: Reach,
    pub suspended: bool,
    /// Permissions the account keeps from the App.
    pub withheld: Box<[Box<[u8]>]>,
}

/// What happened to an installation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Change {
    Created,
    Deleted,
    Suspended,
    Unsuspended,
    Repositories,
}

/// What an App is told about one of its installations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct News {
    pub app: u64,
    pub installation: u64,
    pub account: u64,
    pub change: Change,
}

/// The tables a change is made on before it is kept.
#[derive(Clone, Debug)]
pub(crate) struct Tables {
    pub(crate) accounts: Map<u64, Account>,
    pub(crate) apps: Map<u64, App>,
    pub(crate) installations: Map<u64, Installation>,
    /// The last installation id given.
    pub(crate) installed: u64,
}

/// The forge's Apps, once enabled.
#[derive(Debug)]
pub struct Apps {
    pub(crate) limits: Limits,
    pub(crate) tables: Tables,
    pub(crate) news: Queue<News>,
    pub(crate) lost: u64,
}

impl Apps {
    pub(crate) fn new(limits: Limits) -> Apps {
        Apps {
            limits,
            tables: Tables {
                accounts: Map::with_capacity(limits.accounts),
                apps: Map::with_capacity(limits.apps),
                installations: Map::with_capacity(limits.installations),
                installed: 0,
            },
            news: Queue::with_capacity(limits.news),
            lost: 0,
        }
    }
}

impl Domain {
    #[must_use]
    pub fn account(&self, id: u64) -> Option<&Account> {
        self.apps.as_ref()?.tables.accounts.get(&id)
    }

    #[must_use]
    pub fn app(&self, id: u64) -> Option<&App> {
        self.apps.as_ref()?.tables.apps.get(&id)
    }

    #[must_use]
    pub fn installation(&self, id: u64) -> Option<&Installation> {
        self.apps.as_ref()?.tables.installations.get(&id)
    }

    /// The ids of the installations of `app`, in id order.
    #[must_use]
    pub fn installations(&self, app: u64) -> Box<[u64]> {
        let Some(apps) = &self.apps else { return Box::new([]) };
        let mut ids = List::with_capacity(apps.tables.installations.len());
        for (id, installation) in &apps.tables.installations {
            if installation.app == app {
                ids.push(*id).expect("no more than the installations");
            }
        }
        ids.into_boxed()
    }

    /// The App whose slug is `slug`.
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
    pub fn app_named(&self, slug: &[u8]) -> Option<&App> {
        for (_, app) in &self.apps.as_ref()?.tables.apps {
            if app.slug.as_ref() == slug {
                return Some(app);
            }
        }
        None
    }

    /// The live repositories the installation reaches, as forge id and full
    /// name, in id order. None for an unknown or suspended installation.
    #[must_use]
    pub fn reached(&self, installation: u64) -> Box<[(u32, Box<[u8]>)]> {
        let Some(apps) = &self.apps else { return Box::new([]) };
        let Some(installation) = apps.tables.installations.get(&installation) else { return Box::new([]) };
        let mut found = List::uncapped();
        for (_, repository) in &self.repositories {
            if !repository.gone
                && reached(&apps.tables, installation, &repository.name, Some(repository.id))
                && found.push((repository.id, repository.name.clone())).is_err()
            {
                break;
            }
        }
        let mut found = found.into_boxed();
        found.sort_unstable();
        found
    }

    /// Whether the installation is not suspended, `repository` belongs to its
    /// account and the installation's reach holds it.
    #[must_use]
    pub fn reaches(&self, installation: u64, repository: &[u8]) -> bool {
        let Some(apps) = &self.apps else { return false };
        let Some(installation) = apps.tables.installations.get(&installation) else { return false };
        let mut id = None;
        if let Some(&slot) = self.names.get(repository)
            && let Some(stored) = self.repositories.get(slot)
        {
            id = Some(stored.id);
        }
        reached(&apps.tables, installation, repository, id)
    }

    /// The oldest news not yet popped.
    pub fn pop_news(&mut self) -> Option<News> {
        self.apps.as_mut()?.news.pop()
    }

    /// How many news were dropped for want of room.
    #[must_use]
    pub fn news_lost(&self) -> u64 {
        match &self.apps {
            Some(apps) => apps.lost,
            None => 0,
        }
    }
}

/// Turns Apps on, once.
///
/// # Errors
/// `Exists` when they are already on.
pub fn enable(domain: &mut Domain, limits: Limits) -> Result<(), Error> {
    if domain.apps.is_some() {
        return Err(Error::Exists);
    }
    domain.apps = Some(Apps::new(limits));
    Ok(())
}

/// Adds an account and returns its id, from 1.
///
/// # Errors
/// `Full` past the limits or before `enable`; `TooLarge` for a long login.
pub fn account(domain: &mut Domain, login: &[u8], organization: bool) -> Result<u64, Error> {
    let apps = apps_mut(domain)?;
    fits(login, apps.limits.name_bytes)?;
    if apps.tables.accounts.len() >= apps.limits.accounts {
        return Err(Error::Full);
    }
    let id = next(last(&apps.tables.accounts));
    let account = Account { id, login: Box::from(login), organization };
    apps.tables.accounts.insert(id, account).expect("room checked");
    Ok(id)
}

/// Adds an App owned by `owner`, acting as the user `bot`, and returns its
/// id, from 1.
///
/// # Errors
/// `Missing` for an unknown owner; `TooLarge`, or `Full` past the limits or
/// before `enable`.
pub fn create_app(
    domain: &mut Domain,
    owner: u64,
    slug: &[u8],
    bot: u64,
    permissions: Box<[(Box<[u8]>, Access)]>,
    events: Box<[Box<[u8]>]>,
) -> Result<u64, Error> {
    let apps = apps_mut(domain)?;
    if !apps.tables.accounts.contains_key(&owner) {
        return Err(Error::Missing(What::Account));
    }
    fits(slug, apps.limits.name_bytes)?;
    fit_grants(&apps.limits, &permissions, &events)?;
    if apps.tables.apps.len() >= apps.limits.apps {
        return Err(Error::Full);
    }
    let id = next(last(&apps.tables.apps));
    let app = App { id, slug: Box::from(slug), owner, bot, permissions, events, hook: None, key_revoked: false };
    apps.tables.apps.insert(id, app).expect("room checked");
    Ok(id)
}

/// Sets, or clears, where the App's webhooks go.
///
/// # Errors
/// `Missing` for an unknown App; `TooLarge`, or `Full` before `enable`.
pub fn set_hook(domain: &mut Domain, app: u64, hook: Option<Box<[u8]>>) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    if let Some(hook) = &hook {
        fits(hook, apps.limits.name_bytes)?;
    }
    apps.tables.apps.get_mut(&app).ok_or(Error::Missing(What::App))?.hook = hook;
    Ok(())
}

/// Replaces what the App is granted and the events it hears, and moves its
/// bot's grants to match.
///
/// # Errors
/// `Missing` for an unknown App; `TooLarge`, or `Full` past the limits, for
/// a bot's grant that does not fit, or before `enable`.
pub fn set_app_grants(
    domain: &mut Domain,
    app: u64,
    permissions: Box<[(Box<[u8]>, Access)]>,
    events: Box<[Box<[u8]>]>,
) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    fit_grants(&apps.limits, &permissions, &events)?;
    let mut tables = apps.tables.clone();
    let stored = tables.apps.get_mut(&app).ok_or(Error::Missing(What::App))?;
    stored.permissions = permissions;
    stored.events = events;
    settle(domain, tables, None)
}

/// Revokes the App's key; it stays revoked.
///
/// # Errors
/// `Missing` for an unknown App, `Full` before `enable`.
pub fn revoke_key(domain: &mut Domain, app: u64) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    apps.tables.apps.get_mut(&app).ok_or(Error::Missing(What::App))?.key_revoked = true;
    Ok(())
}

/// Installs `app` on `account` and returns the installation's id, from 1.
/// Queues [`Change::Created`].
///
/// # Errors
/// `Missing` for an unknown App or account; `Full` past the limits, for a
/// bot's grant that does not fit, or before `enable`.
pub fn install(domain: &mut Domain, app: u64, account: u64, reach: Reach) -> Result<u64, Error> {
    let apps = apps_mut(domain)?;
    if !apps.tables.apps.contains_key(&app) {
        return Err(Error::Missing(What::App));
    }
    if !apps.tables.accounts.contains_key(&account) {
        return Err(Error::Missing(What::Account));
    }
    fit_reach(&apps.limits, &reach)?;
    if apps.tables.installations.len() >= apps.limits.installations {
        return Err(Error::Full);
    }
    let mut tables = apps.tables.clone();
    tables.installed = tables.installed.checked_add(1).expect("installation ids fit");
    let id = tables.installed;
    let installation = Installation { id, app, account, reach, suspended: false, withheld: Box::new([]) };
    tables.installations.insert(id, installation).expect("room checked");
    settle(domain, tables, Some(News { app, installation: id, account, change: Change::Created }))?;
    Ok(id)
}

/// Removes the installation. Queues [`Change::Deleted`].
///
/// # Errors
/// `Missing` for an unknown installation, `Full` before `enable`.
pub fn uninstall(domain: &mut Domain, installation: u64) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    let mut tables = apps.tables.clone();
    let removed = tables.installations.remove(&installation).ok_or(Error::Missing(What::Installation))?;
    settle(domain, tables, Some(news(&removed, Change::Deleted)))
}

/// Suspends the installation, or lifts its suspension. Queues
/// [`Change::Suspended`] or [`Change::Unsuspended`].
///
/// # Errors
/// `Missing` for an unknown installation, `Full` before `enable`.
pub fn suspend(domain: &mut Domain, installation: u64, suspended: bool) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    let mut tables = apps.tables.clone();
    let stored = tables.installations.get_mut(&installation).ok_or(Error::Missing(What::Installation))?;
    stored.suspended = suspended;
    let change = if suspended { Change::Suspended } else { Change::Unsuspended };
    let told = news(stored, change);
    settle(domain, tables, Some(told))
}

/// Changes the repositories the installation reaches. Queues
/// [`Change::Repositories`].
///
/// # Errors
/// `Missing` for an unknown installation; `Full` past the limits, for a
/// bot's grant that does not fit, or before `enable`.
pub fn set_reach(domain: &mut Domain, installation: u64, reach: Reach) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    fit_reach(&apps.limits, &reach)?;
    let mut tables = apps.tables.clone();
    let stored = tables.installations.get_mut(&installation).ok_or(Error::Missing(What::Installation))?;
    stored.reach = reach;
    let told = news(stored, Change::Repositories);
    settle(domain, tables, Some(told))
}

/// Withholds the permission named `permission` from the installation, or
/// stops. Queues [`Change::Repositories`].
///
/// # Errors
/// `Missing` for an unknown installation; `TooLarge`, or `Full` past the
/// limits, for a bot's grant that does not fit, or before `enable`.
pub fn withhold(domain: &mut Domain, installation: u64, permission: &[u8], withheld: bool) -> Result<(), Error> {
    let apps = apps_mut(domain)?;
    fits(permission, apps.limits.name_bytes)?;
    let mut tables = apps.tables.clone();
    let stored = tables.installations.get_mut(&installation).ok_or(Error::Missing(What::Installation))?;
    let mut kept = List::with_capacity(apps.limits.permissions);
    let mut was = false;
    for name in &stored.withheld {
        if name.as_ref() == permission {
            was = true;
            if !withheld {
                continue;
            }
        }
        if kept.push(name.clone()).is_err() {
            return Err(Error::Full);
        }
    }
    if withheld && !was && kept.push(Box::from(permission)).is_err() {
        return Err(Error::Full);
    }
    stored.withheld = kept.into_boxed();
    let told = news(stored, Change::Repositories);
    settle(domain, tables, Some(told))
}

fn apps_mut(domain: &mut Domain) -> Result<&mut Apps, Error> {
    domain.apps.as_mut().ok_or(Error::Full)
}

fn last<V>(table: &Map<u64, V>) -> Option<u64> {
    let (id, _) = table.last()?;
    Some(*id)
}

fn next(last: Option<u64>) -> u64 {
    match last {
        Some(last) => last.checked_add(1).expect("ids fit"),
        None => 1,
    }
}

fn news(installation: &Installation, change: Change) -> News {
    News { app: installation.app, installation: installation.id, account: installation.account, change }
}

fn fit_count(length: usize, limit: u32) -> Result<(), Error> {
    match u32::try_from(length) {
        Ok(length) if length <= limit => Ok(()),
        Ok(_) | Err(_) => Err(Error::Full),
    }
}

fn fit_grants(limits: &Limits, permissions: &[(Box<[u8]>, Access)], events: &[Box<[u8]>]) -> Result<(), Error> {
    for (name, _) in permissions {
        fits(name, limits.name_bytes)?;
    }
    for event in events {
        fits(event, limits.name_bytes)?;
    }
    fit_count(permissions.len(), limits.permissions)?;
    fit_count(events.len(), limits.permissions)
}

fn fit_reach(limits: &Limits, reach: &Reach) -> Result<(), Error> {
    match reach {
        Reach::All => Ok(()),
        Reach::Listed(repositories) => fit_count(repositories.len(), limits.listed),
    }
}

/// Keeps `tables` and queues `told`, unless the bots' grants they imply do
/// not fit the repositories' permission maps.
fn settle(domain: &mut Domain, tables: Tables, told: Option<News>) -> Result<(), Error> {
    check(domain, &tables)?;
    grant(domain, &tables);
    let apps = apps_mut(domain)?;
    apps.tables = tables;
    if let Some(told) = told
        && apps.news.try_push(told).is_err()
    {
        apps.lost = apps.lost.saturating_add(1);
    }
    Ok(())
}

/// The part of the repository's name before its first slash.
fn owner(name: &[u8]) -> &[u8] {
    for (index, byte) in name.iter().enumerate() {
        if *byte == b'/' {
            return name.get(..index).unwrap_or(name);
        }
    }
    name
}

fn reached(tables: &Tables, installation: &Installation, name: &[u8], id: Option<u32>) -> bool {
    if installation.suspended {
        return false;
    }
    let Some(account) = tables.accounts.get(&installation.account) else { return false };
    if account.login.as_ref() != owner(name) {
        return false;
    }
    match &installation.reach {
        Reach::All => true,
        Reach::Listed(listed) => match id {
            Some(id) => listed.contains(&id),
            None => false,
        },
    }
}

fn withheld(installation: &Installation, permission: &[u8]) -> bool {
    for name in &installation.withheld {
        if name.as_ref() == permission {
            return true;
        }
    }
    false
}

/// What the installations give `bot` on the repository.
fn wanted(tables: &Tables, repository: &Repository, bot: u64) -> Permission {
    let mut best = Permission::None;
    for (_, installation) in &tables.installations {
        let app = tables.apps.get(&installation.app).expect("an installation's App");
        if app.bot != bot || !reached(tables, installation, &repository.name, Some(repository.id)) {
            continue;
        }
        if withheld(installation, b"contents") {
            continue;
        }
        for (name, access) in &app.permissions {
            if name.as_ref() == b"contents" {
                best = best.max(match access {
                    Access::Read => Permission::Read,
                    Access::Write => Permission::Write,
                    Access::Admin => Permission::Admin,
                });
            }
        }
    }
    best
}

/// Whether no App before `id` acts as `bot`.
fn first_of(tables: &Tables, id: u64, bot: u64) -> bool {
    for (earlier, app) in &tables.apps {
        if *earlier >= id {
            break;
        }
        if app.bot == bot {
            return false;
        }
    }
    true
}

/// Refuses `tables` unless every repository's permission map has room for
/// the bots' grants.
fn check(domain: &Domain, tables: &Tables) -> Result<(), Error> {
    for (_, repository) in &domain.repositories {
        if repository.gone {
            continue;
        }
        let mut added = 0u64;
        let mut removed = 0u64;
        for (id, app) in &tables.apps {
            if !first_of(tables, *id, app.bot) {
                continue;
            }
            let held = repository.permissions.contains_key(&app.bot);
            match (wanted(tables, repository, app.bot), held) {
                (Permission::None, true) => removed = removed.checked_add(1).expect("bounded Apps"),
                (Permission::None, false) | (Permission::Read | Permission::Write | Permission::Admin, true) => {}
                (Permission::Read | Permission::Write | Permission::Admin, false) => {
                    added = added.checked_add(1).expect("bounded Apps");
                }
            }
        }
        let room = u64::from(repository.permissions.capacity()).checked_add(removed).expect("bounded users");
        if u64::from(repository.permissions.len()).checked_add(added).expect("bounded users") > room {
            return Err(Error::Full);
        }
    }
    Ok(())
}

/// Writes the bots' grants into the repositories; `check` has found room.
fn grant(domain: &mut Domain, tables: &Tables) {
    for (_, repository) in &mut domain.repositories {
        if repository.gone {
            continue;
        }
        for pass in [false, true] {
            for (id, app) in &tables.apps {
                if !first_of(tables, *id, app.bot) {
                    continue;
                }
                let wanted = wanted(tables, repository, app.bot);
                if wanted == Permission::None {
                    if !pass {
                        repository.permissions.remove(&app.bot);
                    }
                } else if pass {
                    repository.permissions.insert(app.bot, wanted).expect("room checked");
                }
            }
        }
    }
}

/// Brings the bots' grants up to date after a repository was added.
pub(crate) fn sync(domain: &mut Domain) {
    let Some(apps) = &domain.apps else { return };
    let tables = apps.tables.clone();
    check(domain, &tables).expect("room for the bots' grants");
    grant(domain, &tables);
}
