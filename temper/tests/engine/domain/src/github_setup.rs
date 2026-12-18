//! A GitHub forge's setup in the domain world, without HTTP.
//!
//! The world plays what the routing does around the setup coordinator (`Setup::step`, in
//! `temper-engine-service-component/src/setup/coordinator.rs`), cut down: the root's GitHub requests become
//! the coordinator's events, its `Facts` are read off the world's record map, and each request it answers is done
//! here, the plans on `FakeHost` over the fake forge's Apps. The record map, the carried values and the forges'
//! kinds are the world's own; nothing here runs unless a GitHub forge was kept.
use crate::forge_routes::World;
use skein_fake_forge_domain::{self as fake, apps};
use skein_fake_forge_setup::FakeHost;
use skein_forge_setup::{
    github::{given::Given, limits::Limits as GithubLimits},
    host::{self, Answer, Event as HostEvent, Need, Plan, Transport},
    item::{self, Item as HostItem},
};
use skein_lib::{Duration, Env, Map, Queue, Secret, Token};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_forge_setup::installations::Change;
use temper_engine_domain_forge_setup::setup::{Browser, Event, Facts, Forge as Fact, Limits, Request, Setup, Visit};
use temper_protocol_records::Item;

/// The kind of key a person pastes: the pasted bundle's PEM item.
const PEM: u16 = 11;
/// The bound of one forge's accepted installations.
const INSTALLATIONS: u32 = 16;

/// What the world keeps of its GitHub forges.
pub struct GitHub {
    /// The numbers of the GitHub forges kept so far.
    forges: BTreeSet<u16>,
    host: FakeHost,
    env: Env<host::Limits>,
    setup: Setup,
    /// The forges' records, by forge and `Item::code`.
    records: BTreeMap<(u16, u16), Vec<u8>>,
    /// The values the person's requests carry, by number.
    carried: BTreeMap<u64, Vec<u8>>,
    next_carried: u64,
    /// The key of the paste the coordinator is about to name a run for.
    stashed: Option<Secret>,
    /// The key each paste's run reads.
    keys: BTreeMap<Token, Secret>,
    /// The number each paste carried, by its request.
    pasting: BTreeMap<Token, u64>,
    /// The forges whose paste connected, by the number it carried: they connect once the value is erased.
    pasted: BTreeMap<u64, u16>,
    /// The connect, install, accept and reachable answers the person was given, by reply.
    pub answers: Vec<(Token, engine::ApplicationAnswer)>,
    /// The accepted set last handed down, by forge.
    pub handed: BTreeMap<u16, Box<[u64]>>,
    /// What the browser was answered, by visit.
    browsed: BTreeMap<Token, Browser>,
    next_visit: u64,
    /// The accounts made on the fake forge, by login.
    accounts: BTreeMap<Vec<u8>, u64>,
    apps: u64,
    repositories: u32,
}

impl Default for GitHub {
    fn default() -> Self {
        Self::new()
    }
}

fn host_limits() -> host::Limits {
    host::Limits {
        forges: 4,
        runs: 4,
        states: 4,
        token_bytes: 64,
        head_bytes: 4096,
        headers: 32,
        body_bytes_in: 65536,
        depth: 16,
        chunk: 1024,
        string_bytes: 512,
        body_bytes: 16384,
        inner: 32,
        target_bytes: 4096,
        tls: skein_tls::client::Limits { read: 16384, send: 16384, records: skein_tls::client::MAX_RECORD },
        io: skein_io::Limits { sockets: 8, refusals: 2, receive: 4096, sends: 4, ..skein_io::Limits::TEST },
    }
}

fn given(number: u16, read_only: bool) -> Given {
    Given {
        forge: number,
        // A read-only App's hook is left as GitHub has it.
        repair_hook: !read_only,
        uninstall_strays: false,
        word: b"temper".as_slice().into(),
        web: b"https://github.test".as_slice().into(),
        url: b"https://temper.test/".as_slice().into(),
        redirect_url: b"https://temper.test/connect/redirect".as_slice().into(),
        setup_url: b"https://temper.test/connect/setup".as_slice().into(),
        limits: GithubLimits {
            key_bytes: 1196,
            name_bytes: 34,
            page_bytes: 4096,
            installations: INSTALLATIONS,
            reachable: 4,
            pages: INSTALLATIONS + 1,
            state_life: Duration::from_secs(600),
            deadline: Duration::from_secs(30),
            backoff: Duration::from_millis(100),
            backoff_max: Duration::from_secs(2),
        },
    }
}

fn coordinator() -> Setup {
    Setup::new(&Limits {
        runs: 4,
        states: 4,
        forges: 4,
        installations: INSTALLATIONS,
        life: Duration::from_secs(600),
        name_bytes: 64,
        tag: 0,
        listener: b"https://temper.test/".as_slice().into(),
    })
}

impl GitHub {
    #[must_use]
    pub fn new() -> Self {
        let limits = host_limits();
        Self {
            forges: BTreeSet::new(),
            host: FakeHost::new(&limits, 7),
            env: Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits },
            setup: coordinator(),
            records: BTreeMap::new(),
            carried: BTreeMap::new(),
            next_carried: 1,
            stashed: None,
            keys: BTreeMap::new(),
            pasting: BTreeMap::new(),
            pasted: BTreeMap::new(),
            answers: Vec::new(),
            handed: BTreeMap::new(),
            browsed: BTreeMap::new(),
            next_visit: 1,
            accounts: BTreeMap::new(),
            apps: 0,
            repositories: 0,
        }
    }

    /// Keep a value a person's request will carry; its number and digest, as the request names it.
    pub fn carry(&mut self, value: &[u8]) -> (u64, [u8; 32]) {
        let number = self.next_carried;
        self.next_carried += 1;
        self.carried.insert(number, value.to_vec());
        (number, skein_lib::sha256::digest(value))
    }

    fn record(&self, forge: u16, item: Item) -> Option<&[u8]> {
        self.records.get(&(forge, item.code())).map(Vec::as_slice)
    }

    fn accepted(&self, forge: u16) -> Box<[u64]> {
        match self.record(forge, Item::Accepted) {
            Some(bytes) => item::accepted(bytes, INSTALLATIONS).expect("kept accepted set"),
            None => Box::new([]),
        }
    }

    /// The App the forge's records hold.
    fn app_of(&self, forge: u16) -> Option<u64> {
        item::app_id(self.record(forge, Item::AppId)?).map(core::num::NonZeroU64::get)
    }
}

fn facts(world: &World) -> Facts {
    let github = &world.github;
    let mut forges = Map::with_capacity(u32::try_from(github.forges.len()).expect("few forges"));
    for number in &github.forges {
        let number = *number;
        let mark = match (github.record(number, Item::AppId), github.record(number, Item::AppMade)) {
            (Some(id), Some(made)) => item::app_id(id).is_some() && item::app_made(made).is_some() && made == id,
            _ => false,
        };
        let fact = Fact {
            github: true,
            bot: None,
            ended: world.root.forge_ended(number),
            served: true,
            unreachable: false,
            waiting: false,
            connected: matches!(world.root.forge_connection(number), forge_top::Connection::Connected { .. }),
            accepted: github.accepted(number),
            holds_app: [Item::AppId, Item::AppSlug, Item::AppKey]
                .into_iter()
                .any(|item| github.record(number, item).is_some()),
            mark,
        };
        forges.insert(number, fact).expect("one fact per forge");
    }
    Facts { open: true, advancing: true, figure: 4, forges }
}

/// Step the coordinator on each event, and on the events its requests bring, until none is left.
fn drive(world: &mut World, events: Vec<Event>) {
    let mut todo: VecDeque<Event> = events.into();
    while let Some(event) = todo.pop_front() {
        let facts = facts(world);
        let mut out = Queue::uncapped();
        world.github.setup.step(world.env.now, &facts, event, &mut out);
        while let Some(request) = out.pop() {
            perform(world, request, &mut todo);
        }
    }
}

fn perform(world: &mut World, request: Request, todo: &mut VecDeque<Event>) {
    match request {
        Request::Run { run, plan } | Request::Admit { run, plan } => {
            if let Plan::Paste { .. } = plan
                && let Some(key) = world.github.stashed.take()
            {
                world.github.keys.insert(run, key);
            }
            down(world, host::Request::Run { run, plan }, todo);
        }
        Request::Keep { keep, forge, item, bytes } => {
            let bytes = if item == Item::Origin { b"origin".to_vec() } else { bytes.expose().to_vec() };
            world.github.records.insert((forge, item.code()), bytes);
            todo.push_back(Event::Kept { keep });
        }
        Request::Connect { forge } => connect(world, forge, todo),
        Request::Installations { forge, accepted } => {
            world.github.handed.insert(forge, accepted);
        }
        Request::Forge(event) => {
            // A connect's end leaves its carried row to be erased; the connection starts when it is.
            if let forge_top::Event::ConnectEnded { forge, request, connected, .. } = event.as_ref()
                && let Some(number) = world.github.pasting.remove(request)
                && *connected
            {
                world.github.pasted.insert(number, *forge);
            }
            world.events.push_back(engine::Event::Forge(event));
        }
        Request::Setup { run, end } => world.events.push_back(engine::Event::Setup { run, end }),
        Request::Browser { call, answer } => {
            world.github.browsed.insert(call, answer);
        }
        // This world plays GitHub alone: no tokens are pasted here.
        Request::KeepPasted { .. } => unreachable!("a GitHub world pastes no tokens"),
        Request::TokenRemoved { .. } | Request::Note(_) => {}
    }
}

/// The root's connection, as `lifecycle::connected` states it, then what the connection hears of the installations.
fn connect(world: &mut World, forge: u16, todo: &mut VecDeque<Event>) {
    let github = &world.github;
    let id = item::user(github.record(forge, Item::User).expect("connected User")).expect("valid User").get();
    let slug = github.record(forge, Item::AppSlug).expect("connected slug");
    let mut login = slug.to_vec();
    login.extend_from_slice(forge_top::BOT_LOGIN_SUFFIX);
    let state = forge_top::Connection::Connected { id, login: login.into() };
    world.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Connection { forge, state })));
    todo.push_back(Event::Connected { forge });
    let Some(app) = world.github.app_of(forge) else { return };
    for id in &world.fake.installations(app) {
        let Some(installation) = world.fake.installation(*id) else { continue };
        let account = world.fake.account(installation.account).map(|account| (account.id, account.login.clone()));
        let suspended = installation.suspended;
        todo.push_back(Event::Installation { forge, id: *id, account: account.clone(), change: Change::Created });
        if suspended {
            todo.push_back(Event::Installation { forge, id: *id, account, change: Change::Suspended });
        }
    }
}

/// A request to the host, and what it asks of the owner meanwhile; its ends become events.
fn down(world: &mut World, request: host::Request, todo: &mut VecDeque<Event>) {
    let mut downs = VecDeque::from([request]);
    while let Some(request) = downs.pop_front() {
        let mut up = Queue::uncapped();
        let github = &mut world.github;
        github.env.now = world.env.now;
        github.env.wall = world.env.wall;
        github.host.down(&github.env, &mut world.fake, request, &mut up);
        while let Some(event) = up.pop() {
            match event {
                HostEvent::Need { run, need } => {
                    let answer = answer(&mut world.github, run, need);
                    downs.push_back(host::Request::Answer { run, answer });
                }
                HostEvent::Done { run, outcome } => {
                    // The page is the routing's, held before the coordinator hears the run is done; here a stand-in.
                    if let skein_forge_setup::plan::Outcome::Manifest { state, .. } = &outcome {
                        let (now, forge) = (world.env.now, world.github.run_forge(run));
                        world.github.setup.links_mut().hold_page(now, forge, state.clone(), Box::from(&b"<form>"[..]));
                    }
                    todo.push_back(Event::Done { run, outcome });
                }
                HostEvent::Stop { run, failure } => todo.push_back(Event::Stop { run, failure }),
                HostEvent::Said { .. } | HostEvent::Closed => {}
            }
        }
    }
}

fn record_of(item: HostItem) -> Option<Item> {
    Some(match item {
        HostItem::AdminToken => Item::AdminToken,
        HostItem::ApiToken => Item::ApiToken,
        HostItem::GitToken => Item::GitToken,
        HostItem::User => Item::User,
        HostItem::WebhookSecret => Item::WebhookSecret,
        HostItem::AppMade => Item::AppMade,
        HostItem::AppId => Item::AppId,
        HostItem::AppSlug => Item::AppSlug,
        HostItem::AppKey => Item::AppKey,
        HostItem::Accepted => Item::Accepted,
        HostItem::Pasted | HostItem::Copying => return None,
    })
}

/// A need, answered from the record map and the paste's key.
fn answer(github: &mut GitHub, run: Token, need: Need) -> Answer {
    let forge = github.run_forge(run);
    match need {
        Need::Read(HostItem::Pasted) => Answer::Read(github.keys.get(&run).cloned()),
        Need::Read(item) => match record_of(item) {
            Some(item) => Answer::Read(github.record(forge, item).map(|bytes| Secret::new(Box::from(bytes)))),
            None => Answer::Read(None),
        },
        Need::Write { item, bytes } => {
            let item = record_of(item).expect("the host writes only what it keeps");
            github.records.insert((forge, item.code()), bytes.expose().to_vec());
            Answer::Written
        }
    }
}

impl GitHub {
    /// The forge a live run belongs to.
    fn run_forge(&self, run: Token) -> u16 {
        match self.setup.runs().get(&run) {
            Some(active) => active.forge,
            None => panic!("a need of the unknown run {run:?}"),
        }
    }
}

/// The key a person pasted, read once the coordinator would take the paste.
fn pasted(github: &GitHub, carried: &jig_domain_core::Carried) -> Result<Secret, &'static [u8]> {
    let changed = b"the pasted value changed".as_slice();
    let Some(value) = github.carried.get(&carried.number) else { return Err(changed) };
    if skein_lib::sha256::digest(value) != carried.digest {
        return Err(changed);
    }
    let invalid = b"the pasted value is not a key".as_slice();
    let values = temper_protocol_records::decode_pasted(value).or(Err(invalid))?;
    match values.into_vec().as_slice() {
        [(PEM, key)] if !key.expose().is_empty() => Ok(key.clone()),
        _ => Err(invalid),
    }
}

/// A paste or a replacement: its key read, then the coordinator's event.
fn paste(
    world: &mut World,
    forge: u16,
    request: Token,
    carried: &jig_domain_core::Carried,
    app: Option<core::num::NonZeroU64>,
) {
    let (key, app) = match pasted(&world.github, carried) {
        Ok(key) => {
            let app = match app {
                Some(app) => Ok(app),
                None => match world.github.record(forge, Item::AppId).and_then(item::app_id) {
                    Some(app) => Ok(app),
                    None => Err(b"its records are unreadable".as_slice()),
                },
            };
            (Some(key), app)
        }
        Err(reason) => (None, Err(reason)),
    };
    world.github.stashed = key;
    world.github.pasting.insert(request, carried.number);
    drive(world, vec![Event::Paste { forge, request, app }]);
    world.github.stashed = None;
}

/// What the root asks of the setup, for the GitHub forges; every other request is the world's to ignore.
pub fn request(world: &mut World, request: engine::Request) {
    match request {
        engine::Request::ForgeKept(record) => {
            if record.kind == forge_top::Kind::GitHub && world.github.forges.insert(record.number) {
                let forge = host::Forge {
                    kind: host::Kind::GitHub(given(record.number, record.read_only)),
                    address: skein_io::Addr::Ip(([127, 0, 0, 1], 3001).into()),
                    transport: Transport::Plaintext { name: None },
                };
                let mut up = Queue::uncapped();
                let github = &mut world.github;
                github.host.down(&github.env, &mut world.fake, host::Request::Add(forge), &mut up);
            }
        }
        engine::Request::Connect { forge, request, how: forge_top::How::GitHubApp { app, .. }, carried }
            if world.github.forges.contains(&forge) =>
        {
            paste(world, forge, request, &carried, Some(app));
        }
        engine::Request::Replace { forge, request, carried } if world.github.forges.contains(&forge) => {
            paste(world, forge, request, &carried, None);
        }
        engine::Request::Accept { forge, request, installation } if world.github.forges.contains(&forge) => {
            drive(world, vec![Event::Accept { forge, request, installation }]);
        }
        engine::Request::Manifest { forge, request, back } if world.github.forges.contains(&forge) => {
            drive(world, vec![Event::Manifest { forge, request, back }]);
        }
        engine::Request::Install { forge, request, back } if world.github.forges.contains(&forge) => {
            drive(world, vec![Event::Install { forge, request, back }]);
        }
        engine::Request::Reachable { forge, request, installation, page } if world.github.forges.contains(&forge) => {
            drive(world, vec![Event::Reachable { forge, request, installation, page }]);
        }
        engine::Request::WelcomeRepository { forge, request, installation, account, login }
            if world.github.forges.contains(&forge) =>
        {
            drive(world, vec![Event::Welcome { forge, request, installation, account, login }]);
        }
        engine::Request::EraseCarried { number } => {
            world.github.carried.remove(&number);
            if let Some(forge) = world.github.pasted.remove(&number) {
                let mut todo = VecDeque::new();
                connect(world, forge, &mut todo);
                drive(world, todo.into());
            }
        }
        _ => {}
    }
}

/// Time passes: what the installations tell their Apps reaches the forges that hear it, and the coordinator ticks.
pub fn tick(world: &mut World) {
    if world.github.forges.is_empty() {
        return;
    }
    let mut events = Vec::new();
    while let Some(news) = world.fake.pop_news() {
        let heard = world.github.forges.iter().copied().find(|forge| {
            world.github.app_of(*forge) == Some(news.app)
                && matches!(world.root.forge_connection(*forge), forge_top::Connection::Connected { .. })
        });
        let Some(forge) = heard else { continue };
        let change = match news.change {
            apps::Change::Created => Change::Created,
            apps::Change::Deleted => Change::Deleted,
            apps::Change::Suspended => Change::Suspended,
            apps::Change::Unsuspended => Change::Unsuspended,
            apps::Change::Repositories => Change::Repositories,
        };
        let account = match change {
            Change::Deleted => None,
            _ => world.fake.account(news.account).map(|account| (account.id, account.login.clone())),
        };
        events.push(Event::Installation { forge, id: news.installation, account, change });
    }
    events.push(Event::Tick);
    drive(world, events);
}

/// What a call on a GitHub forge meets before the fake forge: the accepted installation of the forge's App on the
/// repository's owner's account, as `skein-forge-connection` gates calls on installations. `None` for a forge that
/// is not a GitHub one; else the bot the fake is called as, or the answer given at once.
#[must_use]
pub fn gate(world: &World, forge: u16, name: &[u8]) -> Option<Result<u64, skein_forge::api::Error>> {
    let github = &world.github;
    if !github.forges.contains(&forge) {
        return None;
    }
    let app = github.app_of(forge).and_then(|id| world.fake.app(id))?;
    let owner = name.split(|byte| *byte == b'/').next().unwrap_or_default();
    let installation = github.handed.get(&forge).into_iter().flat_map(|accepted| accepted.iter()).find_map(|id| {
        let installation = world.fake.installation(*id).filter(|installation| installation.app == app.id)?;
        let account = world.fake.account(installation.account)?;
        (account.login.as_ref() == owner).then_some(installation)
    });
    Some(match installation {
        None => Err(skein_forge::api::Error::NotInstalled),
        Some(installation) if installation.suspended => Err(skein_forge::api::Error::Forbidden),
        Some(_) => Ok(app.bot),
    })
}

/// The fake forge's side of a story: its Apps, accounts, repositories and installations.
impl World {
    /// An account of the fake forge, with Apps turned on first.
    pub fn github_account(&mut self, login: &[u8]) -> u64 {
        let limits = apps::Limits {
            accounts: 8,
            apps: 8,
            installations: 16,
            listed: 16,
            news: 64,
            permissions: 16,
            name_bytes: 32,
        };
        // Apps are enabled once: a second `enable` answers `Exists`.
        let _ = fake::enable(&mut self.fake, limits);
        let id = fake::account(&mut self.fake, login, false).expect("an account of the fake forge");
        self.github.accounts.insert(login.to_vec(), id);
        id
    }

    /// An App `slug` of the account `owner`, acting as a bot of its own: its id.
    pub fn github_app(&mut self, owner: u64, slug: &[u8]) -> u64 {
        self.github_make_app(owner, slug).0
    }

    /// The same, with the one-time code the manifest's redirect carries.
    pub fn github_make_app(&mut self, owner: u64, slug: &[u8]) -> (u64, Secret) {
        self.github.apps += 1;
        let bot = 1_000 + self.github.apps;
        let github = &mut self.github;
        github.env.now = self.env.now;
        github.env.wall = self.env.wall;
        github.host.make_app(&github.env, &mut self.fake, owner, slug, bot).expect("an App of the fake forge")
    }

    /// A browser visits one of the GitHub forge's setup links, as the routing parses it: the visit's call.
    pub fn github_visit(&mut self, forge: u16, visit: Visit) -> Token {
        let call = Token::new(self.github.next_visit);
        self.github.next_visit += 1;
        drive(self, vec![Event::Visit { forge, call, visit }]);
        call
    }

    /// What the browser was answered for the visit, once the coordinator has played out what it started.
    pub fn github_browsed(&mut self, call: Token) -> Option<Browser> {
        self.github.browsed.remove(&call)
    }

    /// The App the GitHub forge's records hold.
    #[must_use]
    pub fn github_forge_app(&self, forge: u16) -> Option<u64> {
        self.github.app_of(forge)
    }

    /// A repository `name` of the account `login`: its forge id.
    pub fn github_repository(&mut self, login: &[u8], name: &[u8]) -> u32 {
        let owner = *self.github.accounts.get(login).expect("an account made by `github_account`");
        self.github.repositories += 1;
        let id = 1_000 + self.github.repositories;
        let mut full = login.to_vec();
        full.push(b'/');
        full.extend_from_slice(name);
        fake::create_repository(&mut self.fake, &self.fake_env.limits, id, &full, name, owner)
            .expect("a repository of the fake forge");
        id
    }

    /// The App's installation on `account`, reaching the listed repositories: its id.
    pub fn github_install(&mut self, app: u64, account: u64, repositories: &[u32]) -> u64 {
        let reach = apps::Reach::Listed(repositories.into());
        fake::install(&mut self.fake, app, account, reach).expect("an installation")
    }

    /// What a call on the GitHub forge's repository `name` ("owner/name") would be answered at once, if anything.
    pub fn github_gated(&self, forge: u16, name: &[u8]) -> Option<skein_forge::api::Error> {
        gate(self, forge, name).and_then(Result::err)
    }

    /// The git credential the GitHub forge's accepted installation gives its workers: the forge's application
    /// credential, as the forge's git identity names it, valid for an hour.
    pub fn github_credential(&mut self, forge: u16) {
        self.send(engine::Event::Credential {
            number: u32::from(forge),
            generation: 1,
            valid: skein_lib::Duration::from_secs(3600),
        });
    }

    /// The App's webhook URL, as the fake GitHub holds it.
    #[must_use]
    pub fn github_hook(&self, app: u64) -> Option<Box<[u8]>> {
        self.fake.app(app).and_then(|app| app.hook.clone())
    }

    /// Point the App's webhook at `url`, as its owner may on GitHub.
    pub fn github_set_hook(&mut self, app: u64, url: &[u8]) {
        fake::set_hook(&mut self.fake, app, Some(url.into())).expect("a known App");
    }

    /// Revoke the App's key on GitHub: the forges connected as it stop, as the connection ends on a refused key.
    pub fn github_revoke_key(&mut self, app: u64) {
        apps::revoke_key(&mut self.fake, app).expect("a known App");
        let stopped: Vec<u16> = self
            .github
            .forges
            .iter()
            .copied()
            .filter(|forge| {
                self.github.app_of(*forge) == Some(app)
                    && matches!(self.root.forge_connection(*forge), forge_top::Connection::Connected { .. })
            })
            .collect();
        for forge in stopped {
            let state = forge_top::Connection::Stopped { reason: b"KeyRefused".as_slice().into() };
            self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Connection { forge, state })));
        }
    }

    pub fn github_uninstall(&mut self, installation: u64) {
        fake::uninstall(&mut self.fake, installation).expect("a known installation");
    }

    pub fn github_suspend(&mut self, installation: u64) {
        fake::suspend(&mut self.fake, installation, true).expect("a known installation");
    }

    pub fn github_unsuspend(&mut self, installation: u64) {
        fake::suspend(&mut self.fake, installation, false).expect("a known installation");
    }
}
