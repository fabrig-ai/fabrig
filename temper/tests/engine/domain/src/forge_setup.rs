//! A forge's setup in the domain world, without HTTP.
//!
//! The world plays what the routing does around the setup coordinator (`Setup::step`, in
//! `temper-engine-service-component/src/setup/coordinator.rs`), cut down: the root's GitHub requests and a connected
//! Forgejo's token pastes become the coordinator's events, its `Facts` are read off the world's record map, and each
//! request it answers is done here, the plans on `FakeHost` over the fake forge's Apps, users and tokens. The record
//! map, the carried values and the forges' kinds are the world's own; nothing here runs unless a forge was kept.
//!
//! A kept Forgejo a story asked to start locally (`start_locally`) is an owned, managed or fake one whose start the
//! coordinator decides, as the routing keeps it: its handover file is the world's own, its restore, the box's start
//! and the set up's first repository are stepped as the routing steps them, and it connects through `ConnectLocal`.
use crate::forge_routes::World;
use skein_fake_forge_domain::{self as fake, api as raw, apps, users};
use skein_fake_forge_setup::FakeHost;
use skein_forge_setup::{
    github::{given::Given, limits::Limits as GithubLimits},
    given::Given as ForgejoGiven,
    host::{self, Answer, Event as HostEvent, Need, Plan, Transport},
    item::{self, Item as HostItem},
    limits::Limits as ForgejoLimits,
};
use skein_lib::{Duration, Env, Map, Queue, Secret, Token};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_forge_setup::local::{Admin, First, LocalFact, ReadAgain, Source, Trigger, Unread};
use temper_engine_domain_forge_setup::making::{Fact as MakingFact, Row as MakingRow};
use temper_engine_domain_forge_setup::setup::{Browser, Event, Facts, Forge as Fact, Limits, Request, Setup, Visit};
use temper_engine_domain_forge_setup::{forgejo, installations::Change, local};
use temper_protocol_records::Item;

/// The kind of key a person pastes: the pasted bundle's PEM item.
const PEM: u16 = 11;
/// The bound of one forge's accepted installations.
const INSTALLATIONS: u32 = 16;
/// The admin token's item in a pasted bundle.
const ADMIN: u16 = 1;
/// The most bytes of a file the fake host commits: the starter workflow fits.
const STARTER_BYTES: u32 = 4096;
/// Where a managed forge's webhook listener is.
const LISTENER: core::net::SocketAddr =
    core::net::SocketAddr::V4(core::net::SocketAddrV4::new(core::net::Ipv4Addr::LOCALHOST, 7101));

/// The tokens a Forgejo's paste carries: the item codes with their values.
type Tokens = Box<[(u16, Secret)]>;

/// A local forge's handover file, as the world keeps it: what is on disk, and how reading or removing it fails.
#[derive(Default)]
struct Handover {
    content: Option<Secret>,
    /// What the box's preparation leaves once the first read of it has found the file as it was.
    later: Option<Secret>,
    /// How many times the file has been read.
    reads: u32,
    unreadable: Option<Unread>,
    removal: Option<i32>,
}

/// What the world keeps of its forges' setup.
pub struct ForgeSetup {
    /// The numbers of the GitHub forges kept so far.
    forges: BTreeSet<u16>,
    /// The numbers of the Forgejo forges kept so far.
    forgejos: BTreeSet<u16>,
    /// The Forgejo forges kept in `Managed` mode: the ones an admin connects and a person adopts on.
    managed: BTreeSet<u16>,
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
    /// The tokens of the paste the coordinator is about to name a run for.
    stashed_tokens: Option<Tokens>,
    /// The tokens each paste's run reads before the records.
    held: BTreeMap<Token, Tokens>,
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
    /// The tokens made on the fake forge's users.
    tokens: u64,
    /// The forges a story starts locally, which the coordinator's start decides.
    local: BTreeSet<u16>,
    /// The local forges whose start the coordinator keeps in this life of the root.
    started: BTreeSet<u16>,
    /// The handover file of each local forge.
    handovers: BTreeMap<u16, Handover>,
    /// How many repositories the fake forge's seeding made, by forge: those the start adopts.
    seeded: BTreeMap<u16, u64>,
    /// The local forges whose setup file names a sign-in: an owned forge restored with one reads its handover again
    /// after its reconcile.
    sign_ins: BTreeSet<u16>,
    /// The root has restored: the coordinator has been told so.
    restored: bool,
}

fn host_limits() -> host::Limits {
    host::Limits {
        forges: 8,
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

/// A Forgejo's given, as its Check needs it: the bot's login from the record, and small limits.
fn forgejo_given(number: u16, bot: &[u8]) -> ForgejoGiven {
    ForgejoGiven {
        forge: number,
        bot_login: bot.into(),
        bot_email: b"bot@forgejo.test".as_slice().into(),
        admin_name: b"admin".as_slice().into(),
        api_name: b"api".as_slice().into(),
        git_name: b"git".as_slice().into(),
        orgs: Box::new([]),
        org_owner: None,
        person: None,
        adopted: Box::new([]),
        listener: None,
        word: b"temper".as_slice().into(),
        limits: ForgejoLimits {
            orgs: 2,
            repositories: 2,
            reachable: 4,
            files: 1,
            file_bytes: 4096,
            deadline: Duration::from_secs(30),
            copy_deadline: Duration::from_secs(300),
            backoff: Duration::from_millis(100),
            backoff_max: Duration::from_secs(2),
        },
    }
}

/// A managed Forgejo's given, as the routing gives it: the bot of its record, the names its admin's plans make,
/// no organizations yet and no person, and the listener its hooks call.
fn managed_given(number: u16, bot: &forge_top::Bot) -> ForgejoGiven {
    let mut given = forgejo_given(number, &bot.login);
    given.bot_email.clone_from(&bot.email);
    given.admin_name = b"admin".as_slice().into();
    given.listener = Some(LISTENER);
    given.limits.orgs = 4;
    given.limits.repositories = 4;
    given
}

/// A local forge's given: a managed one's, with room for a first repository's files and a fake's repositories.
fn local_given(number: u16, bot: &forge_top::Bot) -> ForgejoGiven {
    let mut given = managed_given(number, bot);
    given.limits.files = 4;
    given.limits.repositories = 8;
    given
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

impl ForgeSetup {
    #[must_use]
    pub fn new(config: &fake::Config) -> Self {
        let limits = host_limits();
        // The starter workflow a first repository's Create commits is larger than the world's stock files.
        let mut config = config.clone();
        config.limits.content_bytes = config.limits.content_bytes.max(STARTER_BYTES);
        Self {
            forges: BTreeSet::new(),
            forgejos: BTreeSet::new(),
            managed: BTreeSet::new(),
            host: FakeHost::new(&limits, &config, 7),
            env: Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits },
            setup: coordinator(),
            records: BTreeMap::new(),
            carried: BTreeMap::new(),
            next_carried: 1,
            stashed: None,
            keys: BTreeMap::new(),
            stashed_tokens: None,
            held: BTreeMap::new(),
            pasting: BTreeMap::new(),
            pasted: BTreeMap::new(),
            answers: Vec::new(),
            handed: BTreeMap::new(),
            browsed: BTreeMap::new(),
            next_visit: 1,
            accounts: BTreeMap::new(),
            apps: 0,
            repositories: 0,
            tokens: 0,
            local: BTreeSet::new(),
            started: BTreeSet::new(),
            handovers: BTreeMap::new(),
            seeded: BTreeMap::new(),
            sign_ins: BTreeSet::new(),
            restored: false,
        }
    }

    /// The root restarts: its local forges are kept again and restored again, and no file is read before.
    pub fn restarted(&mut self) {
        self.started.clear();
        self.restored = false;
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
    let github = &world.setup;
    let kept = github.forges.len().checked_add(github.forgejos.len()).expect("few forges");
    let mut forges = Map::with_capacity(u32::try_from(kept).expect("few forges"));
    for number in github.forges.union(&github.forgejos) {
        let number = *number;
        let is_github = github.forges.contains(&number);
        let bot = match world.root.forge_record(number) {
            Some(record) if !is_github && !record.bot.login.is_empty() => Some(record.bot.login.clone()),
            Some(_) | None => None,
        };
        let mark = match (github.record(number, Item::AppId), github.record(number, Item::AppMade)) {
            (Some(id), Some(made)) => item::app_id(id).is_some() && item::app_made(made).is_some() && made == id,
            _ => false,
        };
        let fact = Fact {
            github: is_github,
            bot,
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
            local: local_fact(world, number),
            making: making_fact(world, number),
        };
        forges.insert(number, fact).expect("one fact per forge");
    }
    Facts { open: true, advancing: true, figure: 4, forges }
}

/// What the forge's rows ask, as the routing reads them off the root: its made row due for adoption, and its oldest
/// waiting row with the starter its first commit holds.
fn making_fact(world: &World, forge: u16) -> Option<MakingFact> {
    let due = world.root.making_due(forge);
    let next = world.root.next_making(forge).map(|row| {
        let forges = world.root.forges();
        let record =
            forges.rows.iter().find(|record| record.number == row.key.forge).expect("making belongs to a kept forge");
        let label = match &record.first {
            Some(first) => first.label.as_ref(),
            None => match record.mode {
                forge_top::Mode::Owned | forge_top::Mode::Fake => b"temper-host".as_slice(),
                forge_top::Mode::Managed | forge_top::Mode::Connected => b"docker".as_slice(),
            },
        };
        let files = Box::new([host::File {
            path: temper_forge_setup::STARTER_PATH.into(),
            content: temper_forge_setup::starter_workflow(label).expect("admission checks the runner label"),
        }]);
        MakingRow { key: row.key.clone(), from: row.from.clone(), files }
    });
    if due.is_none() && next.is_none() {
        return None;
    }
    Some(MakingFact { due, next })
}

/// What a local forge's start reads off the records and the root, when its step is due or an adoption is pending.
fn local_fact(world: &World, forge: u16) -> Option<LocalFact> {
    let setup = &world.setup;
    if !setup.setup.local_due(forge) && !setup.setup.local_adopting(forge) {
        return None;
    }
    // The world's records are whole: a kept admin token is a valid one, and its origin is this forge's.
    let admin = if setup.record(forge, Item::AdminToken).is_some() { Admin::Valid } else { Admin::Missing };
    Some(LocalFact { admin, origin: None, adopted: world.root.adopted_ids(forge) })
}

/// The most ticks a start's own steps take between two events: each is due the tick after the one before it.
const START_TICKS: u32 = 64;

/// Step the coordinator on each event, and on the events its requests bring, until none is left. A local start's due
/// step or next adoption goes on at the next tick, as the routing ticks the coordinator each turn.
fn drive(world: &mut World, events: Vec<Event>) {
    let mut todo: VecDeque<Event> = events.into();
    let mut ticks = 0;
    loop {
        while let Some(event) = todo.pop_front() {
            let facts = facts(world);
            let mut out = Queue::uncapped();
            world.setup.setup.step(world.env.now, &facts, event, &mut out);
            while let Some(request) = out.pop() {
                perform(world, request, &mut todo);
            }
        }
        let setup = &world.setup;
        let due =
            setup.local.iter().any(|forge| setup.setup.local_due(*forge) || setup.setup.local_adoption_due(*forge, 4));
        if !due || ticks == START_TICKS {
            return;
        }
        ticks += 1;
        todo.push_back(Event::Tick);
    }
}

fn perform(world: &mut World, request: Request, todo: &mut VecDeque<Event>) {
    match request {
        Request::Run { run, plan } | Request::Admit { run, plan } => {
            if let Plan::Paste { .. } = plan
                && let Some(key) = world.setup.stashed.take()
            {
                world.setup.keys.insert(run, key);
            }
            // An admin's Reconcile holds the pasted token for its Create too: the run is the same.
            if let Plan::Check { .. } | Plan::Reconcile { .. } = plan
                && let Some(tokens) = world.setup.stashed_tokens.take()
            {
                world.setup.held.insert(run, tokens);
            }
            down(world, host::Request::Run { run, plan }, todo);
        }
        Request::Keep { keep, forge, item, bytes } => {
            let bytes = if item == Item::Origin { b"origin".to_vec() } else { bytes.expose().to_vec() };
            world.setup.records.insert((forge, item.code()), bytes);
            todo.push_back(Event::Kept { keep });
        }
        // A managed forge connects as the bot its records name, once its admin's token is kept: the carried token of
        // the admin is erased apart, never queued for a connect after.
        Request::Connect { forge } | Request::ConnectLocal { forge } => connect(world, forge, todo),
        Request::Installations { forge, accepted } => {
            world.setup.handed.insert(forge, accepted);
        }
        Request::Forge(event) => {
            // A connect's end leaves its carried row to be erased; the connection starts when it is.
            if let forge_top::Event::ConnectEnded { forge, request, connected, .. } = event.as_ref()
                && let Some(number) = world.setup.pasting.remove(request)
                && *connected
            {
                world.setup.pasted.insert(number, *forge);
            }
            // The adoption of a made repository names it by the forge's id: the world knows it by name.
            if let forge_top::Event::MakingMade { key, id, .. } = event.as_ref()
                && let Ok(id) = u32::try_from(*id)
            {
                let mut full = key.org.to_vec();
                full.push(b'/');
                full.extend_from_slice(&key.name);
                world.located_names.insert(id, full.into());
            }
            world.events.push_back(engine::Event::Forge(event));
        }
        Request::Setup { run, end } => {
            world.setup.held.remove(&run);
            world.events.push_back(engine::Event::Setup { run, end });
        }
        Request::Browser { call, answer } => {
            world.setup.browsed.insert(call, answer);
        }
        Request::KeepPasted { keep, forge, run, item } => {
            let value = held(&world.setup, run, item.code()).expect("the run holds the item it keeps");
            world.setup.records.insert((forge, item.code()), value.expose().to_vec());
            todo.push_back(Event::Kept { keep });
        }
        Request::ReadHandover { forge, run } => {
            let result = world.setup.read_handover(forge);
            todo.push_back(Event::HandoverRead { forge, run, result });
        }
        Request::RemoveHandover { forge, run } => {
            let result = world.setup.remove_handover(forge);
            todo.push_back(Event::HandoverRemoved { forge, run, result });
        }
        Request::TokenRemoved { .. } | Request::Note(_) => {}
    }
}

/// The root's connection, as `lifecycle::connected` states it, then what the connection hears of the installations.
fn connect(world: &mut World, forge: u16, todo: &mut VecDeque<Event>) {
    let github = &world.setup;
    if github.forgejos.contains(&forge) {
        // A Forgejo's login is the bot's the root holds once the checked user was told (`BotLogin`).
        let id = item::user(github.record(forge, Item::User).expect("connected User")).expect("valid User").get();
        let login = world.root.forge_record(forge).expect("a kept forge").bot.login.clone();
        let state = forge_top::Connection::Connected { id, login };
        world.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Connection { forge, state })));
        return;
    }
    let id = item::user(github.record(forge, Item::User).expect("connected User")).expect("valid User").get();
    let slug = github.record(forge, Item::AppSlug).expect("connected slug");
    let mut login = slug.to_vec();
    login.extend_from_slice(forge_top::BOT_LOGIN_SUFFIX);
    let state = forge_top::Connection::Connected { id, login: login.into() };
    world.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Connection { forge, state })));
    todo.push_back(Event::Connected { forge });
    let Some(app) = world.setup.app_of(forge) else { return };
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
        let github = &mut world.setup;
        github.env.now = world.env.now;
        github.env.wall = world.env.wall;
        github.host.down(&github.env, &mut world.fake, request, &mut up);
        while let Some(event) = up.pop() {
            match event {
                // The copy's mark is the row's: it is written once the root has kept it (`MakingCopied`).
                HostEvent::Need { run, need: Need::Write { item: HostItem::Copying, .. } } => {
                    todo.push_back(Event::Copying { run });
                }
                HostEvent::Need { run, need: Need::Read(HostItem::Copying) } => {
                    let copying = match world.setup.setup.making_key(run) {
                        Some(key) => world.root.making(key).is_some_and(|row| row.copying),
                        None => false,
                    };
                    let answer = Answer::Read(copying.then(|| Secret::new(Box::from([1]))));
                    downs.push_back(host::Request::Answer { run, answer });
                }
                HostEvent::Need { run, need } => {
                    let answer = answer(&mut world.setup, run, need);
                    downs.push_back(host::Request::Answer { run, answer });
                }
                HostEvent::Done { run, outcome } => {
                    // The page is the routing's, held before the coordinator hears the run is done; here a stand-in.
                    if let skein_forge_setup::plan::Outcome::Manifest { state, .. } = &outcome {
                        let (now, forge) = (world.env.now, world.setup.run_forge(run));
                        world.setup.setup.links_mut().hold_page(now, forge, state.clone(), Box::from(&b"<form>"[..]));
                    }
                    todo.push_back(Event::Done { run, outcome });
                }
                HostEvent::Stop { run, failure } => todo.push_back(Event::Stop { run, failure }),
                HostEvent::Said { run, words } => todo.push_back(Event::Said { run, words }),
                HostEvent::Closed => {}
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
fn answer(github: &mut ForgeSetup, run: Token, need: Need) -> Answer {
    let forge = github.run_forge(run);
    match need {
        Need::Read(HostItem::Pasted) => Answer::Read(github.keys.get(&run).cloned()),
        Need::Read(item) => match record_of(item) {
            Some(item) => match held(github, run, item.code()) {
                Some(value) => Answer::Read(Some(value.clone())),
                None => Answer::Read(github.record(forge, item).map(|bytes| Secret::new(Box::from(bytes)))),
            },
            None => Answer::Read(None),
        },
        Need::Write { item, bytes } => {
            let item = record_of(item).expect("the host writes only what it keeps");
            github.records.insert((forge, item.code()), bytes.expose().to_vec());
            Answer::Written
        }
    }
}

impl ForgeSetup {
    /// The handover file's content, or why it is unreadable.
    fn read_handover(&mut self, forge: u16) -> Result<Option<Secret>, Unread> {
        let Some(file) = self.handovers.get_mut(&forge) else { return Ok(None) };
        file.reads += 1;
        let found = match file.unreadable {
            Some(why) => Err(why),
            None => Ok(file.content.clone()),
        };
        if let Some(prepared) = file.later.take() {
            file.content = Some(prepared);
        }
        found
    }

    /// The handover file is removed, or the errno the story set fails it with.
    fn remove_handover(&mut self, forge: u16) -> Result<(), i32> {
        let Some(file) = self.handovers.get_mut(&forge) else { return Ok(()) };
        if let Some(errno) = file.removal {
            return Err(errno);
        }
        file.content = None;
        Ok(())
    }

    /// The forge a live run belongs to.
    fn run_forge(&self, run: Token) -> u16 {
        match self.setup.runs().get(&run) {
            Some(active) => active.forge,
            None => panic!("a need of the unknown run {run:?}"),
        }
    }
}

/// The value of the item a paste's run holds.
fn held(setup: &ForgeSetup, run: Token, code: u16) -> Option<&Secret> {
    let tokens = setup.held.get(&run)?;
    tokens.iter().find_map(|(held, value)| (*held == code).then_some(value))
}

/// The bytes a person's request carries, once their digest is the request's.
fn carried_bytes<'a>(github: &'a ForgeSetup, carried: &jig_domain_core::Carried) -> Result<&'a [u8], &'static [u8]> {
    let changed = b"the pasted value changed".as_slice();
    let Some(value) = github.carried.get(&carried.number) else { return Err(changed) };
    if skein_lib::sha256::digest(value) != carried.digest {
        return Err(changed);
    }
    Ok(value)
}

/// The key a person pasted, read once the coordinator would take the paste.
fn pasted(github: &ForgeSetup, carried: &jig_domain_core::Carried) -> Result<Secret, &'static [u8]> {
    let value = carried_bytes(github, carried)?;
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
    let (key, app) = match pasted(&world.setup, carried) {
        Ok(key) => {
            let app = match app {
                Some(app) => Ok(app),
                None => match world.setup.record(forge, Item::AppId).and_then(item::app_id) {
                    Some(app) => Ok(app),
                    None => Err(b"its records are unreadable".as_slice()),
                },
            };
            (Some(key), app)
        }
        Err(reason) => (None, Err(reason)),
    };
    world.setup.stashed = key;
    world.setup.pasting.insert(request, carried.number);
    drive(world, vec![Event::Paste { forge, request, app }]);
    world.setup.stashed = None;
}

/// A connected Forgejo's pasted tokens, to connect or to replace: the bundle read and checked, its values held for the
/// run, then the coordinator's event.
fn tokens(world: &mut World, forge: u16, request: Token, carried: &jig_domain_core::Carried, replacing: bool) {
    let values = match carried_bytes(&world.setup, carried) {
        Ok(bytes) => forgejo::pasted_tokens(bytes, replacing),
        Err(reason) => Err(reason),
    };
    let items = match values {
        Ok(values) => {
            let items = forgejo::pasted_items(&values);
            world.setup.stashed_tokens = Some(values);
            Ok(items)
        }
        Err(reason) => Err(reason),
    };
    world.setup.pasting.insert(request, carried.number);
    drive(world, vec![Event::Tokens { forge, request, items }]);
    world.setup.stashed_tokens = None;
}

/// A managed Forgejo's admin connects: the carried token read as the routing reads it and held for the run, the
/// first repository's Create built, then the coordinator's event. The carried value is never queued for a connect
/// after its erase: the forge connects when the admin's token is kept.
fn admin(
    world: &mut World,
    forge: u16,
    request: Token,
    first: Option<forge_top::FirstAsk>,
    carried: &jig_domain_core::Carried,
) {
    let facts = facts(world);
    let (pasted, create) = if world.setup.setup.refusal(&facts, forge).is_some() {
        world.setup.carried.remove(&carried.number);
        (Err(b"".as_slice()), None)
    } else {
        match pasted_admin(&world.setup, carried) {
            Ok(token) => {
                world.setup.stashed_tokens = Some(Box::new([(ADMIN, token)]));
                (Ok(()), first.map(|first| first_repository(forge, &first)))
            }
            Err(reason) => (Err(reason), None),
        }
    };
    drive(world, vec![Event::Admin { forge, request, pasted, create }]);
    world.setup.stashed_tokens = None;
}

/// The admin's token, read once the coordinator would take the paste.
fn pasted_admin(setup: &ForgeSetup, carried: &jig_domain_core::Carried) -> Result<Secret, &'static [u8]> {
    let value = carried_bytes(setup, carried)?;
    let invalid = b"the pasted value is not a token".as_slice();
    let values = match temper_protocol_records::decode_pasted(value) {
        Ok(values) => values,
        Err(temper_protocol_records::PastedError::Version) => {
            return Err(temper_protocol_records::PastedError::Version.message());
        }
        Err(temper_protocol_records::PastedError::Unreadable) => return Err(invalid),
    };
    match values.into_vec().as_slice() {
        [(ADMIN, token)] if !token.expose().is_empty() => Ok(token.clone()),
        _ => Err(invalid),
    }
}

/// The first repository's Create, as the routing builds it, or the words it is refused with.
fn first_repository(forge: u16, first: &forge_top::FirstAsk) -> Result<Plan, &'static [u8]> {
    let Some(content) = temper_forge_setup::starter_workflow(&first.label) else {
        return Err(b"the runner label is invalid");
    };
    let plan = Plan::Create {
        forge,
        org: first.org.clone(),
        repository: first.repository.clone(),
        files: Box::new([host::File { path: temper_forge_setup::STARTER_PATH.into(), content }]),
    };
    let limits =
        managed_given(forge, &forge_top::Bot { login: Box::new([]), name: Box::new([]), email: Box::new([]) }).limits;
    assert!(
        skein_forge_setup::given::check_create(&limits, host_limits().string_bytes, &plan).is_ok(),
        "the first repository's names and starter fit a managed forge's Create"
    );
    Ok(plan)
}

/// A local forge is kept: it joins the host once, and its start is kept in each life of the root, as
/// `runtime.rs::keep_layer` keeps it.
fn kept_local(world: &mut World, record: &forge_top::ForgeRecord) {
    let forge = record.number;
    if world.setup.forgejos.insert(forge) {
        if record.mode == forge_top::Mode::Managed {
            world.setup.managed.insert(forge);
        }
        let kind = host::Kind::Forgejo(local_given(forge, &record.bot));
        let added = host::Forge {
            kind,
            address: skein_io::Addr::Ip(([127, 0, 0, 1], 3001).into()),
            transport: Transport::Plaintext { name: None },
        };
        let mut up = Queue::uncapped();
        let github = &mut world.setup;
        github.host.down(&github.env, &mut world.fake, host::Request::Add(added), &mut up);
    }
    if !world.setup.started.insert(forge) {
        return;
    }
    let start = local_start(&world.setup, record);
    drive(world, vec![Event::LocalKept { forge, local: start }]);
}

/// A local forge's start, as `runtime.rs::local` builds it.
fn local_start(setup: &ForgeSetup, record: &forge_top::ForgeRecord) -> local::Local {
    let restored = setup.restored;
    let first = match &record.first {
        Some(forge_top::FirstIntent::Empty(intent)) => {
            Some(first_of(record.number, intent.playground, intent.sample, &intent.org, &intent.repository))
        }
        Some(forge_top::FirstIntent::Copies { .. } | forge_top::FirstIntent::Nothing) | None => None,
    };
    local::Local {
        source: if record.mode == forge_top::Mode::Managed { Source::Managed } else { Source::Prepared },
        // A newly asked owned group is prepared only at the box's started; the others at their own start.
        pending: !restored || record.mode != forge_top::Mode::Owned,
        restored,
        // A box's owned forge whose setup file names a sign-in reads its handover again after its reconcile.
        read_again: if !restored && record.mode == forge_top::Mode::Owned && setup.sign_ins.contains(&record.number) {
            ReadAgain::AfterReconcile
        } else {
            ReadAgain::No
        },
        handover: None,
        file: local::FileStep::Idle,
        first,
        repositories: setup.seeded.get(&record.number).copied().unwrap_or(0),
        adopting: None,
        trigger: if record.mode == forge_top::Mode::Fake {
            Trigger::StartFake
        } else if record.asked {
            Trigger::StartAsked
        } else {
            Trigger::Start
        },
    }
}

/// The first repository a start makes: its `Create` with the starter, the playground's or the sample's files, as
/// `lifecycle::first_of` builds it, checked against a local forge's given.
fn first_of(forge: u16, playground: bool, sample: bool, org: &[u8], repository: &[u8]) -> First {
    let label = b"temper-host";
    let starter = host::File {
        path: temper_forge_setup::STARTER_PATH.into(),
        content: temper_forge_setup::starter_workflow(label).expect("an admitted runner label"),
    };
    let files: Box<[host::File]> = if playground {
        Box::new([
            starter,
            host::File {
                path: temper_forge_setup::PLAYGROUND_PATH.into(),
                content: temper_forge_setup::PLAYGROUND_MAIN.into(),
            },
        ])
    } else if sample {
        Box::new([
            host::File {
                path: temper_forge_setup::SAMPLE_HELLO_PATH.into(),
                content: temper_forge_setup::SAMPLE_HELLO.into(),
            },
            host::File {
                path: temper_forge_setup::SAMPLE_TEST_PATH.into(),
                content: temper_forge_setup::SAMPLE_TEST.into(),
            },
            host::File {
                path: temper_forge_setup::STARTER_PATH.into(),
                content: temper_forge_setup::sample_workflow(label).expect("an admitted runner label"),
            },
        ])
    } else {
        Box::new([starter])
    };
    let plan = Plan::Create { forge, org: org.into(), repository: repository.into(), files };
    let bot = forge_top::Bot { login: Box::new([]), name: Box::new([]), email: Box::new([]) };
    assert!(
        skein_forge_setup::given::check_create(&local_given(forge, &bot).limits, host_limits().string_bytes, &plan)
            .is_ok(),
        "the first repository's names and files fit a local forge's Create"
    );
    First { plan, org: org.into(), repository: repository.into() }
}

/// The root asks a local forge's set up: its first repository is set, the root is told the box is setting up, and the
/// box's preparation is started.
fn set_up(world: &mut World, forge: u16, request: Token, first: &forge_top::SetUpFirst) {
    let first = match first {
        forge_top::SetUpFirst::Empty { org, repository, playground, sample } => {
            Some(first_of(forge, *playground, *sample, org, repository))
        }
        forge_top::SetUpFirst::Copies { .. } | forge_top::SetUpFirst::Nothing => None,
    };
    drive(world, vec![Event::LocalFirst { forge, first }]);
    let answer = forge_top::SetUpAnswer::SettingUp;
    let event = forge_top::Event::SetUpAnswered { forge, request, answer };
    world.events.push_back(engine::Event::Forge(Box::new(event)));
    drive(world, vec![Event::LocalStarted { forge }]);
}

/// A person's adoption asks the managed forge for the bot's access to the repository; any other forge gives it.
pub fn access(
    world: &mut World,
    forge: u16,
    request: Token,
    owner: Box<[u8]>,
    name: Box<[u8]>,
    expected: Option<core::num::NonZeroU64>,
) {
    if world.setup.managed.contains(&forge) {
        drive(world, vec![Event::Access { forge, request, owner, name, expected }]);
        return;
    }
    let event = forge_top::Event::AccessAnswered { forge, request, answer: Ok(()) };
    world.events.push_back(engine::Event::Forge(Box::new(event)));
}

/// What the root asks of the setup, for the forges kept; every other request is the world's to ignore.
pub fn request(world: &mut World, request: engine::Request) {
    match request {
        engine::Request::ForgeKept(record) => {
            let local = record.kind == forge_top::Kind::Forgejo && world.setup.local.contains(&record.number);
            if local {
                kept_local(world, &record);
                return;
            }
            let kind = match record.kind {
                forge_top::Kind::GitHub if world.setup.forges.insert(record.number) => {
                    host::Kind::GitHub(given(record.number, record.read_only))
                }
                forge_top::Kind::Forgejo if world.setup.forgejos.insert(record.number) => {
                    if record.mode == forge_top::Mode::Managed {
                        world.setup.managed.insert(record.number);
                        host::Kind::Forgejo(managed_given(record.number, &record.bot))
                    } else {
                        host::Kind::Forgejo(forgejo_given(record.number, &record.bot.login))
                    }
                }
                forge_top::Kind::GitHub | forge_top::Kind::Forgejo => return,
            };
            let forge = host::Forge {
                kind,
                address: skein_io::Addr::Ip(([127, 0, 0, 1], 3001).into()),
                transport: Transport::Plaintext { name: None },
            };
            let mut up = Queue::uncapped();
            let github = &mut world.setup;
            github.host.down(&github.env, &mut world.fake, host::Request::Add(forge), &mut up);
        }
        engine::Request::SetUp { forge, request, first } if world.setup.local.contains(&forge) => {
            set_up(world, forge, request, &first);
        }
        engine::Request::Connect { forge, request, how: forge_top::How::GitHubApp { app, .. }, carried }
            if world.setup.forges.contains(&forge) =>
        {
            paste(world, forge, request, &carried, Some(app));
        }
        engine::Request::Connect { forge, request, how: forge_top::How::ForgejoTokens, carried }
            if world.setup.forgejos.contains(&forge) =>
        {
            tokens(world, forge, request, &carried, false);
        }
        engine::Request::Connect { forge, request, how: forge_top::How::ForgejoAdmin { first }, carried }
            if world.setup.managed.contains(&forge) =>
        {
            admin(world, forge, request, first, &carried);
        }
        engine::Request::Replace { forge, request, carried } if world.setup.forges.contains(&forge) => {
            paste(world, forge, request, &carried, None);
        }
        engine::Request::Replace { forge, request, carried } if world.setup.forgejos.contains(&forge) => {
            tokens(world, forge, request, &carried, true);
        }
        engine::Request::Accept { forge, request, installation } if world.setup.forges.contains(&forge) => {
            drive(world, vec![Event::Accept { forge, request, installation }]);
        }
        engine::Request::Manifest { forge, request, back } if world.setup.forges.contains(&forge) => {
            drive(world, vec![Event::Manifest { forge, request, back }]);
        }
        engine::Request::Install { forge, request, back } if world.setup.forges.contains(&forge) => {
            drive(world, vec![Event::Install { forge, request, back }]);
        }
        engine::Request::Reachable { forge, request, installation, page } if world.setup.forges.contains(&forge) => {
            drive(world, vec![Event::Reachable { forge, request, installation, page }]);
        }
        engine::Request::WelcomeRepository { forge, request, installation, account, login }
            if world.setup.forges.contains(&forge) =>
        {
            drive(world, vec![Event::Welcome { forge, request, installation, account, login }]);
        }
        engine::Request::MakingCopied { key } => {
            if let Some(run) = world.setup.setup.making_run(&key) {
                let mut todo = VecDeque::new();
                down(world, host::Request::Answer { run, answer: Answer::Written }, &mut todo);
                drive(world, todo.into());
            }
        }
        engine::Request::EraseCarried { number } => {
            world.setup.carried.remove(&number);
            if let Some(forge) = world.setup.pasted.remove(&number) {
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
    if world.setup.forges.is_empty() && world.setup.forgejos.is_empty() {
        return;
    }
    let mut events = Vec::new();
    // The root has restored: the local forges kept before it may start.
    if !world.setup.restored && !world.setup.local.is_empty() && world.root.ready() {
        world.setup.restored = true;
        events.push(Event::Restored);
    }
    while let Some(news) = world.fake.pop_news() {
        let heard = world.setup.forges.iter().copied().find(|forge| {
            world.setup.app_of(*forge) == Some(news.app)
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
/// repository's owner's account, as `skein-forge-connection` gates calls on installations. A managed Forgejo's calls
/// are made as its `User`, the bot its admin's connect made. `None` for any other forge; else the bot the fake is
/// called as, or the answer given at once.
#[must_use]
pub fn gate(world: &World, forge: u16, name: &[u8]) -> Option<Result<u64, skein_forge::api::Error>> {
    let github = &world.setup;
    if github.managed.contains(&forge) {
        let user = item::user(github.record(forge, Item::User)?)?;
        return Some(Ok(user.get()));
    }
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

/// The fake forge's side of a story: its Apps, accounts, repositories and installations, and its users and tokens.
impl World {
    /// A user of the fake Forgejo, with users turned on first: its id.
    pub fn forgejo_user(&mut self, login: &[u8], admin: bool) -> u64 {
        let limits = users::Limits { users: 8, tokens: 32, orgs: 4, name_bytes: 32 };
        // Users are enabled once: a second `enable` answers `Exists`.
        let _ = users::enable(&mut self.fake, limits);
        users::user(&mut self.fake, login, admin).expect("a user of the fake forge")
    }

    /// An access token of the user, called `name`: its secret, which only its digest outlives on the fake forge.
    pub fn forgejo_token(&mut self, user: u64, name: &[u8]) -> Vec<u8> {
        self.setup.tokens += 1;
        let mut secret = b"token-".to_vec();
        secret.extend_from_slice(self.setup.tokens.to_string().as_bytes());
        users::token(&mut self.fake, user, name, &secret).expect("a token of the fake forge");
        secret
    }

    /// Revoke the token with this secret: the forge refuses it from now on.
    pub fn forgejo_revoke(&mut self, secret: &[u8]) {
        users::revoke(&mut self.fake, secret).expect("users of the fake forge");
    }

    /// An organization of the fake Forgejo, owned by the user `owner`: its id.
    pub fn forgejo_org(&mut self, name: &[u8], owner: u64) -> u64 {
        users::org(&mut self.fake, name, owner).expect("an organization of the fake forge")
    }

    /// A repository `name` of the user `owner`, who holds its admin grant: its forge id.
    pub fn forgejo_repository(&mut self, owner: u64, name: &[u8]) -> u64 {
        let login = self.fake.user(owner).expect("a user of the fake forge").login.clone();
        self.setup.repositories += 1;
        let id = 1_000 + self.setup.repositories;
        let mut full = login.to_vec();
        full.push(b'/');
        full.extend_from_slice(name);
        fake::create_repository(&mut self.fake, &self.fake_env.limits, id, &full, name, owner)
            .expect("a repository of the fake forge");
        u64::from(id)
    }

    /// A public repository `name` of the user `owner` (made if there is none), holding `files` on main beside its
    /// README: the address a copy of it names.
    pub fn forgejo_public_repository(&mut self, owner: &[u8], name: &[u8], files: &[(&[u8], &[u8])]) -> Vec<u8> {
        let user = match self.fake.user_named(owner) {
            Some(user) => user.id,
            None => self.forgejo_user(owner, false),
        };
        let mut full = owner.to_vec();
        full.push(b'/');
        full.extend_from_slice(name);
        self.setup.repositories += 1;
        let id = 1_000 + self.setup.repositories;
        fake::create_repository(&mut self.fake, &self.fake_env.limits, id, &full, name, user)
            .expect("a public repository of the fake forge");
        let author = fake::Signature { name: owner.into(), email: b"source@example.invalid".as_slice().into() };
        for (path, content) in files {
            fake::create_file(
                &mut self.fake,
                &self.fake_env,
                &full,
                b"main",
                path,
                content,
                b"Add file",
                author.clone(),
                user,
            )
            .expect("a file of the public repository");
        }
        let mut address = b"https://source.invalid/".to_vec();
        address.extend_from_slice(&full);
        address
    }

    /// The user that owns the organization `name` of the fake Forgejo.
    #[must_use]
    pub fn forgejo_org_owner(&self, name: &[u8]) -> Option<u64> {
        self.fake.org(name).map(|org| org.owner)
    }

    /// Whether the fake Forgejo has the repository `full` ("owner/name").
    #[must_use]
    pub fn forgejo_has(&self, full: &[u8]) -> bool {
        self.fake.repository_id(full).is_some()
    }

    /// The files on the main branch of the fake Forgejo's repository `full`, by path.
    #[must_use]
    pub fn forgejo_files(&self, full: &[u8]) -> Vec<Box<[u8]>> {
        let tip = self.fake.branch(full, b"main");
        let Some(object) = tip.and_then(|tip| self.fake.object(tip)) else { return Vec::new() };
        let mut paths = Vec::new();
        for (path, _) in &object.tree {
            paths.push(path.clone());
        }
        paths
    }

    /// The paths of the files on main of the fake Forgejo's repository `full`, in the order its commits added them.
    #[must_use]
    pub fn forgejo_added(&self, full: &[u8]) -> Vec<Box<[u8]>> {
        let mut commits = Vec::new();
        let mut next = self.fake.branch(full, b"main");
        while let Some(object) = next.and_then(|commit| self.fake.object(commit)) {
            commits.push(object);
            next = object.parent;
        }
        let mut added: Vec<Box<[u8]>> = Vec::new();
        for object in commits.iter().rev() {
            for (path, _) in &object.tree {
                if !added.contains(path) {
                    added.push(path.clone());
                }
            }
        }
        added
    }

    /// What the user `login` holds on the fake Forgejo's repository `full`: none for an unknown user or repository.
    #[must_use]
    pub fn forgejo_grant(&self, full: &[u8], login: &[u8]) -> raw::Permission {
        let Some(user) = self.fake.user_named(login) else { return raw::Permission::None };
        self.fake.permission(full, user.id).unwrap_or(raw::Permission::None)
    }

    /// The content of the file `path` on main of the fake Forgejo's repository `full`.
    #[must_use]
    pub fn forgejo_file(&self, full: &[u8], path: &[u8]) -> Option<Vec<u8>> {
        let tip = self.fake.branch(full, b"main")?;
        self.fake.object(tip)?.tree.get(path).map(|content| content.to_vec())
    }

    /// The urls of the hooks on the fake Forgejo's repository `full`.
    #[must_use]
    pub fn forgejo_hooks(&self, full: &[u8]) -> Vec<Box<[u8]>> {
        let Some(id) = self.fake.repository_id(full) else { return Vec::new() };
        self.fake.repository_hooks(id).iter().map(|hook| hook.url.clone()).collect()
    }

    /// The url the managed Forgejo's hooks call: its listener's.
    #[must_use]
    pub fn forgejo_listener(&self, forge: u16) -> Box<[u8]> {
        skein_forge_setup::reconcile::hook_url(LISTENER, forge).expect("a loopback listener")
    }

    /// The forge, once kept as an owned, managed or fake one, starts as the setup coordinator decides: it reads its
    /// handover file, takes over, reconciles from its records and connects, and nothing else connects it. Told before
    /// the forge is kept.
    pub fn start_locally(&mut self, forge: u16) {
        self.setup.local.insert(forge);
    }

    /// The forge's setup file names a sign-in, so its start reads the handover a second time after its reconcile. Told
    /// before the forge is kept.
    pub fn sign_in_named(&mut self, forge: u16) {
        self.setup.sign_ins.insert(forge);
    }

    /// The box's preparation leaves `token` in the forge's handover file after the next read of it has found it as it
    /// was.
    pub fn handover_prepared_later(&mut self, forge: u16, token: &[u8]) {
        self.setup.handovers.entry(forge).or_default().later = Some(Secret::new(Box::from(token)));
    }

    /// How many times the forge's handover file has been read.
    #[must_use]
    pub fn handover_reads(&self, forge: u16) -> u32 {
        self.setup.handovers.get(&forge).map_or(0, |file| file.reads)
    }

    /// The forge's handover file holds the admin's token, or is not there.
    pub fn handover_file(&mut self, forge: u16, token: Option<&[u8]>) {
        self.setup.handovers.entry(forge).or_default().content = token.map(|token| Secret::new(Box::from(token)));
    }

    /// Whether the forge's handover file is there.
    #[must_use]
    pub fn handover_present(&self, forge: u16) -> bool {
        self.setup.handovers.get(&forge).is_some_and(|file| file.content.is_some())
    }

    /// The forge's handover file cannot be read: the kernel refuses it with `errno`.
    pub fn handover_unreadable(&mut self, forge: u16, errno: i32) {
        self.setup.handovers.entry(forge).or_default().unreadable = Some(Unread::Kernel(errno));
    }

    /// The forge's handover file cannot be removed: the kernel refuses it with `errno`.
    pub fn handover_removal_fails(&mut self, forge: u16, errno: i32) {
        self.setup.handovers.entry(forge).or_default().removal = Some(errno);
    }

    /// The fake forge's start finds `count` seeded repositories, numbered from 1, and adopts each.
    pub fn seeded_repositories(&mut self, forge: u16, count: u64) {
        self.setup.seeded.insert(forge, count);
    }

    /// A repository of the user `owner` with the forge's id `id`, as a fake forge's seeding makes it.
    pub fn forgejo_seeded(&mut self, owner: u64, name: &[u8], id: u32) {
        let login = self.fake.user(owner).expect("a user of the fake forge").login.clone();
        let mut full = login.to_vec();
        full.push(b'/');
        full.extend_from_slice(name);
        fake::create_repository(&mut self.fake, &self.fake_env.limits, id, &full, name, owner)
            .expect("a seeded repository of the fake forge");
    }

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
        self.setup.accounts.insert(login.to_vec(), id);
        id
    }

    /// An App `slug` of the account `owner`, acting as a bot of its own: its id.
    pub fn github_app(&mut self, owner: u64, slug: &[u8]) -> u64 {
        self.github_make_app(owner, slug).0
    }

    /// The same, with the one-time code the manifest's redirect carries.
    pub fn github_make_app(&mut self, owner: u64, slug: &[u8]) -> (u64, Secret) {
        self.setup.apps += 1;
        let bot = 1_000 + self.setup.apps;
        let github = &mut self.setup;
        github.env.now = self.env.now;
        github.env.wall = self.env.wall;
        github.host.make_app(&github.env, &mut self.fake, owner, slug, bot).expect("an App of the fake forge")
    }

    /// A browser visits one of the GitHub forge's setup links, as the routing parses it: the visit's call.
    pub fn github_visit(&mut self, forge: u16, visit: Visit) -> Token {
        let call = Token::new(self.setup.next_visit);
        self.setup.next_visit += 1;
        drive(self, vec![Event::Visit { forge, call, visit }]);
        call
    }

    /// What the browser was answered for the visit, once the coordinator has played out what it started.
    pub fn github_browsed(&mut self, call: Token) -> Option<Browser> {
        self.setup.browsed.remove(&call)
    }

    /// The App the GitHub forge's records hold.
    #[must_use]
    pub fn github_forge_app(&self, forge: u16) -> Option<u64> {
        self.setup.app_of(forge)
    }

    /// A repository `name` of the account `login`: its forge id.
    pub fn github_repository(&mut self, login: &[u8], name: &[u8]) -> u32 {
        let owner = *self.setup.accounts.get(login).expect("an account made by `github_account`");
        self.setup.repositories += 1;
        let id = 1_000 + self.setup.repositories;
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
            .setup
            .forges
            .iter()
            .copied()
            .filter(|forge| {
                self.setup.app_of(*forge) == Some(app)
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
