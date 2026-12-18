//! What GitHub answers the plans' sends, read from the domain's Apps and installations.
use crate::key;
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, apps, users};
use skein_forge::forgejo::{document as forgejo_document, request as forgejo_request};
use skein_forge::github::{
    document::{self, Access, Account, AppOwner, Document, Hook, Level, Levels, Minted, Reachable, Row},
    pin::PAGE_CAP,
    request::Request,
};
use skein_forge_setup::{
    call::Auth,
    plan::{Reply, Welcome},
};
use skein_lib::{Decimal, Env, List, Queue, Rng, Secret, Time, Wall, bytes, usize_of};

const TOKEN: &[u8] = b"fake-installation-token-";
const HOUR: u64 = 3_600_000_000_000;

/// The one-time codes of the Apps a person made, each until it is used or expires.
#[derive(Debug)]
pub(crate) struct Codes {
    entries: Queue<Code>,
}
#[derive(Debug)]
struct Code {
    text: Box<[u8]>,
    app: u64,
    expiry: Time,
}
impl Codes {
    pub(crate) fn new(capacity: u32) -> Self {
        Self { entries: Queue::with_capacity(capacity.max(1)) }
    }
    /// Holds the code of `app` until `expiry`; the oldest goes if the table is full.
    pub(crate) fn issue(&mut self, code: Box<[u8]>, app: u64, expiry: Time) {
        if self.entries.room() == 0 {
            let _oldest = self.entries.pop().expect("a full nonzero table");
        }
        self.entries.push(Code { text: code, app, expiry });
    }
    /// The App a live code converts, once.
    fn take(&mut self, code: &[u8], now: Time) -> Option<u64> {
        let mut found = None;
        for _ in 0..self.entries.len() {
            let entry = self.entries.pop().expect("bounded traversal");
            if now >= entry.expiry {
                continue;
            }
            if skein_lib::sha256::equal(&entry.text, code) {
                found = Some(entry.app);
            } else {
                self.entries.push(entry);
            }
        }
        found
    }
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
}

/// GitHub, for the length of one send.
pub(crate) struct Peer<'a> {
    pub(crate) domain: &'a mut fake::Domain,
    pub(crate) codes: &'a mut Codes,
    pub(crate) now: Time,
    pub(crate) wall: Wall,
}
impl Peer<'_> {
    /// The answer to `request` as `auth` makes it; Welcome's proof asks for the raw row.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "setup sends a few of the dialect's requests; the rest are no route"
    )]
    pub(crate) fn answer(&mut self, request: Request, auth: &Auth, welcome: bool) -> Reply {
        match request {
            Request::Conversion { code } => self.conversion(&code),
            Request::BotUser { slug } => match self.domain.app_named(&slug) {
                Some(app) => Reply::GitHubDocument(Document::BotUser(app.bot)),
                None => Reply::Status(404),
            },
            Request::Reachable { page, per_page } => self.reachable(auth, page, per_page, welcome),
            other => match signed(self.domain, auth) {
                Ok(app) => self.as_app(app, other, welcome),
                Err(Refused::Unsigned) => Reply::Unsigned,
                Err(Refused::Status(status)) => Reply::Status(status),
            },
        }
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "setup sends a few of the dialect's requests; the rest are no route"
    )]
    fn as_app(&mut self, app: u64, request: Request, welcome: bool) -> Reply {
        match request {
            Request::App => match self.domain.app(app) {
                Some(stored) => Reply::GitHubDocument(Document::App(app_document(self.domain, stored))),
                None => Reply::Status(404),
            },
            Request::HookConfig => Reply::GitHubDocument(self.hook(app)),
            Request::SetHook { url } => {
                if apps::set_hook(self.domain, app, Some(url)).is_err() {
                    return Reply::Status(422);
                }
                Reply::GitHubDocument(self.hook(app))
            }
            Request::Installation { id } => match self.owned(app, id) {
                Some(row) if welcome => Reply::GitHubWelcome(Welcome::Installation(Some(row))),
                None if welcome => Reply::GitHubWelcome(Welcome::Installation(None)),
                Some(row) => Reply::GitHubDocument(Document::Installation(row)),
                None => Reply::Status(404),
            },
            Request::Installations { page } => self.installations(app, page),
            Request::Mint { installation, scope: _ } => self.mint(app, installation),
            // Setup never uninstalls in the fake.
            Request::Uninstall { .. } => Reply::Empty,
            _ => Reply::Status(404),
        }
    }

    fn conversion(&mut self, code: &[u8]) -> Reply {
        let Some(app) = self.codes.take(code, self.now) else { return Reply::Status(404) };
        let Some(stored) = self.domain.app(app) else { return Reply::Status(404) };
        let Some(owner) = self.domain.account(stored.owner) else { return Reply::Status(404) };
        Reply::GitHubDocument(Document::Conversion(document::Conversion {
            id: app,
            slug: stored.slug.clone(),
            owner: owner.login.clone(),
            owner_id: owner.id,
            pem: key::pem(app),
            webhook_secret: Secret::new(bytes::copy_of(b"fake-webhook-secret")),
        }))
    }

    fn hook(&self, app: u64) -> Document {
        let url = match self.domain.app(app) {
            Some(stored) => stored.hook.clone().unwrap_or_default(),
            None => Box::default(),
        };
        Document::HookConfig(Hook { url })
    }

    /// The installation as its App reads it, or none when it is not that App's.
    fn owned(&self, app: u64, id: u64) -> Option<document::Installation> {
        let row = self.domain.installation(id)?;
        if row.app != app {
            return None;
        }
        let account = self.domain.account(row.account)?;
        let workflows = self.level(app, row, b"workflows");
        Some(document::Installation {
            id,
            login: account.login.clone(),
            account: account.id,
            kind: if account.organization { Account::Organization } else { Account::User },
            created: self.wall,
            suspended: row.suspended,
            workflows,
        })
    }

    /// The level the installation gives the permission: none if withheld or not granted.
    fn level(&self, app: u64, row: &apps::Installation, name: &[u8]) -> Level {
        for withheld in &row.withheld {
            if withheld.as_ref() == name {
                return Level::None;
            }
        }
        let Some(stored) = self.domain.app(app) else { return Level::None };
        for (granted, access) in &stored.permissions {
            if granted.as_ref() == name {
                return match access {
                    apps::Access::Read => Level::Read,
                    apps::Access::Write | apps::Access::Admin => Level::Write,
                };
            }
        }
        Level::None
    }

    fn installations(&self, app: u64, page: u32) -> Reply {
        let ids = self.domain.installations(app);
        let skip = usize_of(page.saturating_sub(1)).saturating_mul(usize_of(PAGE_CAP));
        let mut rows = List::with_capacity(PAGE_CAP);
        for id in ids.iter().skip(skip).take(usize_of(PAGE_CAP)) {
            if let Some(row) = self.owned(app, *id) {
                rows.push(Row::Installation(row)).expect("a page of at most the cap");
            }
        }
        Reply::GitHubRows(rows.into_boxed())
    }

    fn mint(&self, app: u64, id: u64) -> Reply {
        let Some(row) = self.domain.installation(id) else { return Reply::Status(404) };
        if row.app != app {
            return Reply::Status(404);
        }
        if row.suspended {
            return Reply::Status(403);
        }
        let permissions = Levels {
            contents: self.level(app, row, b"contents"),
            pull_requests: self.level(app, row, b"pull_requests"),
        };
        let expires = Wall::from_nanos(self.wall.as_nanos().saturating_add(HOUR));
        let token = Secret::new(bytes::concat(&[TOKEN, Decimal::of(id).as_bytes()]));
        Reply::GitHubDocument(Document::Minted(Minted { permissions, token, expires }))
    }

    /// One page of what an installation's token reaches. Welcome's proof is the one row of an
    /// installation that lists exactly one repository it reaches.
    fn reachable(&self, auth: &Auth, page: u32, per_page: u32, welcome: bool) -> Reply {
        let Auth::Bearer(token) = auth else { return Reply::Status(401) };
        let Some(digits) = token.expose().strip_prefix(TOKEN) else { return Reply::Status(401) };
        let Some(id) = bytes::decimal(digits) else { return Reply::Status(401) };
        let Some(row) = self.domain.installation(id) else { return Reply::Status(401) };
        let Some(account) = self.domain.account(row.account) else { return Reply::Status(401) };
        if row.suspended {
            return Reply::Status(403);
        }
        let found = self.domain.reached(id);
        if welcome {
            let single = match &row.reach {
                apps::Reach::Listed(listed) => listed.len() == 1,
                apps::Reach::All => false,
            };
            let proof = match found.first() {
                Some((repository, full)) if single && found.len() == 1 => {
                    Some(reachable_row(account, *repository, full))
                }
                _ => None,
            };
            return Reply::GitHubWelcome(Welcome::Repository(proof));
        }
        let skip = usize_of(page.saturating_sub(1)).saturating_mul(usize_of(per_page));
        let mut rows = List::with_capacity(per_page);
        for (repository, full) in found.iter().skip(skip).take(usize_of(per_page)) {
            rows.push(Row::Reachable(reachable_row(account, *repository, full))).expect("a page of at most per_page");
        }
        Reply::GitHubRows(rows.into_boxed())
    }
}

fn reachable_row(account: &apps::Account, repository: u32, full: &[u8]) -> Reachable {
    let name = match bytes::find(full, b"/") {
        Some(slash) => full.get(slash.saturating_add(1)..).unwrap_or(full),
        None => full,
    };
    Reachable {
        id: u64::from(repository),
        owner: account.id,
        login: account.login.clone(),
        name: bytes::copy_of(name),
        private: false,
    }
}

/// The App `auth` signs as, or the reply a request with it gets: a key of no App cannot sign,
/// and a key of another App, a revoked key or an unknown App is refused.
fn signed(domain: &fake::Domain, auth: &Auth) -> Result<u64, Refused> {
    let Auth::App { id, key: secret } = auth else { return Err(Refused::Status(401)) };
    let Some(made) = key::app_of(secret.expose()) else { return Err(Refused::Unsigned) };
    match domain.app(*id) {
        Some(app) if made == *id && !app.key_revoked => Ok(*id),
        Some(_) | None => Err(Refused::Status(401)),
    }
}
enum Refused {
    Unsigned,
    Status(u16),
}

/// The App as GitHub's document gives it.
pub(crate) fn app_document(domain: &fake::Domain, app: &apps::App) -> document::App {
    let mut owner = None;
    if let Some(account) = domain.account(app.owner) {
        let kind = if account.organization { Account::Organization } else { Account::User };
        owner = Some(AppOwner { id: account.id, login: account.login.clone(), kind });
    }
    let mut permissions = List::with_capacity(u32::try_from(app.permissions.len()).expect("few permissions"));
    for (name, access) in &app.permissions {
        let access = match access {
            apps::Access::Read => Access::Read,
            apps::Access::Write => Access::Write,
            apps::Access::Admin => Access::Admin,
        };
        permissions.push(document::Permission { name: name.clone(), access }).expect("one per permission");
    }
    document::App {
        id: app.id,
        slug: app.slug.clone(),
        owner,
        permissions: permissions.into_boxed(),
        events: app.events.clone(),
    }
}

/// The most items a Forgejo's list answers, and how many it gives a page without a limit.
pub(crate) const MAX_ITEMS: u32 = 50;
pub(crate) const DEFAULT_ITEMS: u32 = 30;

/// What a Forgejo answers a send, read from and written to the domain's users, tokens and orgs.
/// The caller is the user the token belongs to: an unknown or revoked token, or none, is refused
/// with 401, and a non-administrator asking for what an administrator does with 403. A token it
/// makes has a secret from `rng`, of which the domain keeps the digest. Any request the plans
/// send but this does not answer has no route.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "Check, Reconcile, Adopt and Create send a few requests; the rest are no route"
)]
pub(crate) fn forgejo(
    domain: &mut fake::Domain,
    env: &Env<fake::Config>,
    rng: &mut Rng,
    request: &forgejo_request::Request,
    auth: &Auth,
) -> Reply {
    use forgejo_request::Request;
    let Auth::Token(secret) = auth else { return Reply::Status(401) };
    let Some(id) = domain.token_user(secret.expose()) else { return Reply::Status(401) };
    let Some(caller) = domain.user(id).cloned() else { return Reply::Status(401) };
    match request {
        Request::User => user_reply(&caller),
        Request::UserOf { login } => match domain.user_named(login) {
            Some(found) => user_reply(found),
            None => Reply::Status(404),
        },
        Request::ApiSettings => {
            Reply::Document(Box::new(forgejo_document::Document::ApiSettings(forgejo_document::ApiSettings {
                max_response_items: MAX_ITEMS,
                default_paging_num: DEFAULT_ITEMS,
            })))
        }
        Request::Org { name } => match domain.org(name) {
            Some(org) => org_reply(org),
            None => Reply::Status(404),
        },
        Request::CreateUser { login, email, full_name, .. } if caller.admin => {
            match users::user_full(domain, login, false, email, full_name) {
                Ok(id) => match domain.user(id) {
                    Some(made) => user_reply(made),
                    None => Reply::Status(500),
                },
                Err(error) => refused(&error),
            }
        }
        Request::Tokens { login, page } if caller.admin => tokens_reply(domain, secret, login, *page),
        Request::CreateToken { login, name, .. } if caller.admin => {
            let Some(owner) = id_of(domain, login) else { return Reply::Status(404) };
            let mut random = [0_u8; 20];
            fill(rng, &mut random);
            let value = hex_bytes(&random);
            if let Err(error) = users::token(domain, owner, name, &value) {
                return refused(&error);
            }
            for (id, kept) in &domain.tokens_of(owner) {
                if kept == name {
                    let tail = bytes::copy_of(last_eight(&value));
                    let document = token_document(*id, name, &tail, Some(Secret::new(value)));
                    return Reply::Document(Box::new(forgejo_document::Document::Token(document)));
                }
            }
            Reply::Status(500)
        }
        Request::DeleteToken { login, id } if caller.admin => {
            let Some(owner) = id_of(domain, login) else { return Reply::Status(404) };
            for (held, name) in &domain.tokens_of(owner) {
                if held == id {
                    return match users::delete_token(domain, owner, name) {
                        Ok(()) => Reply::Empty,
                        Err(error) => refused(&error),
                    };
                }
            }
            Reply::Status(404)
        }
        Request::CreateOrg { person, name } if caller.admin => {
            let Some(owner) = id_of(domain, person) else { return Reply::Status(404) };
            match users::org(domain, name, owner) {
                Ok(_) => match domain.org(name) {
                    Some(made) => org_reply(made),
                    None => Reply::Status(500),
                },
                Err(error) => refused(&error),
            }
        }
        Request::CreateRepository { .. } if caller.admin => crate::creation::answer(domain, env, &caller, request),
        Request::Branch { .. } | Request::Raw { .. } | Request::CreateFile { .. } => {
            crate::creation::answer(domain, env, &caller, request)
        }
        Request::Migrate { .. } | Request::DeleteRepository { .. } if caller.admin => {
            crate::copying::answer(domain, env, &caller, request)
        }
        Request::Repository { .. }
        | Request::RepositoryById { .. }
        | Request::Permission { .. }
        | Request::AddCollaborator { .. }
        | Request::RepoHooks { .. }
        | Request::CreateRepoHook { .. }
        | Request::DeleteRepoHook { .. } => crate::repositories::answer(domain, &caller, request),
        Request::CreateUser { .. }
        | Request::Tokens { .. }
        | Request::CreateToken { .. }
        | Request::DeleteToken { .. }
        | Request::CreateOrg { .. }
        | Request::CreateRepository { .. }
        | Request::Migrate { .. }
        | Request::DeleteRepository { .. } => Reply::Status(403),
        _ => Reply::Status(404),
    }
}

/// A page of the user's tokens. Only the caller's own token is known by its last eight; the
/// domain keeps no other's.
fn tokens_reply(domain: &fake::Domain, secret: &Secret, login: &[u8], page: forgejo_request::Page) -> Reply {
    let Some(owner) = domain.user_named(login) else { return Reply::Status(404) };
    let size = page.limit.unwrap_or(DEFAULT_ITEMS).clamp(1, MAX_ITEMS);
    let skip = usize_of(page.page.unwrap_or(1).max(1).saturating_sub(1)).saturating_mul(usize_of(size));
    let mut rows = List::with_capacity(size);
    let own = domain.token_id(secret.expose());
    for (id, name) in domain.tokens_of(owner.id).iter().skip(skip).take(usize_of(size)) {
        let tail = if own == Some(*id) { last_eight(secret.expose()) } else { &[] };
        rows.push(forgejo_document::Row::Token(token_document(*id, name, tail, None))).expect("a page");
    }
    Reply::Rows(rows.into_boxed())
}

fn user_reply(user: &users::User) -> Reply {
    Reply::Document(Box::new(forgejo_document::Document::User(forgejo_document::User {
        id: user.id,
        login: user.login.clone(),
        is_admin: user.admin,
        full_name: user.full_name.clone(),
    })))
}

fn org_reply(org: &users::Org) -> Reply {
    Reply::Document(Box::new(forgejo_document::Document::Org(forgejo_document::Org {
        id: org.id,
        name: org.name.clone(),
    })))
}

fn token_document(id: u64, name: &[u8], last_eight: &[u8], value: Option<Secret>) -> forgejo_document::AccessToken {
    forgejo_document::AccessToken { id, name: name.into(), scopes: Box::new([]), last_eight: last_eight.into(), value }
}

/// The last eight bytes of a token's secret, as Forgejo lists them.
fn last_eight(secret: &[u8]) -> &[u8] {
    secret.get(secret.len().saturating_sub(8)..).unwrap_or_default()
}

fn id_of(domain: &fake::Domain, login: &[u8]) -> Option<u64> {
    let found = domain.user_named(login)?;
    Some(found.id)
}

/// The status Forgejo gives a change the domain refused.
#[expect(clippy::wildcard_enum_match_arm, reason = "the users' changes refuse with these three")]
pub(crate) fn refused(error: &fake::api::Error) -> Reply {
    match error {
        fake::api::Error::Full => Reply::Status(503),
        fake::api::Error::Exists | fake::api::Error::TooLarge => Reply::Status(422),
        fake::api::Error::Missing(_) => Reply::Status(404),
        fake::api::Error::Forbidden => Reply::Status(403),
        _ => Reply::Status(500),
    }
}

/// Fills `out` from the host's seeded random.
pub(crate) fn fill(rng: &mut Rng, out: &mut [u8]) {
    for chunk in out.chunks_mut(8) {
        let drawn = rng.next_u64().to_le_bytes();
        for (byte, from) in chunk.iter_mut().zip(drawn) {
            *byte = from;
        }
    }
}

fn hex_bytes(random: &[u8]) -> Box<[u8]> {
    let mut text = bytes::zeroed(random.len().saturating_mul(2));
    for (pair, byte) in text.chunks_mut(2).zip(random) {
        for (place, nibble) in pair.iter_mut().zip([byte.wrapping_shr(4), *byte]) {
            *place = bytes::hex_digit(nibble);
        }
    }
    text
}
