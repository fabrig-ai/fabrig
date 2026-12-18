//! A world to run plans in: a domain with Apps, a fake host and an owner answering from records.
use crate::FakeHost;
use skein_fake_forge_domain::{
    self as fake,
    api::{Checks, Setup},
    apps,
};
use skein_forge_setup::{
    github::{given::Given, limits::Limits as Github},
    given::Given as Forgejo,
    host::{self, Answer, Event, Forge, Kind, Need, Plan, Request, Transport},
    item::Item,
    limits::Limits as ForgejoLimits,
    plan::{Failure, Outcome, Stage, Why},
};
use skein_lib::{Duration, Env, List, Queue, Secret, Time, Token, Wall};

pub(crate) const FORGE: u16 = 4;

pub(crate) fn limits() -> host::Limits {
    host::Limits {
        forges: 3,
        runs: 3,
        states: 2,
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

pub(crate) fn given(number: u16) -> Given {
    Given {
        forge: number,
        repair_hook: true,
        uninstall_strays: false,
        word: b"kit".as_slice().into(),
        web: b"https://github.test".as_slice().into(),
        url: b"https://kit.test/".as_slice().into(),
        redirect_url: b"https://kit.test/connect/redirect".as_slice().into(),
        setup_url: b"https://kit.test/connect/setup".as_slice().into(),
        limits: Github {
            key_bytes: 1196,
            name_bytes: 34,
            page_bytes: 4096,
            installations: 8,
            reachable: 1,
            pages: 4,
            state_life: Duration::from_secs(600),
            deadline: Duration::from_secs(30),
            backoff: Duration::from_millis(100),
            backoff_max: Duration::from_secs(2),
        },
    }
}

pub(crate) fn forge(given: Given) -> Forge {
    forge_of(Kind::GitHub(given))
}

/// A Forgejo's given: the number, and the small limits its Check needs none of.
pub(crate) fn forgejo_given(number: u16) -> Forgejo {
    Forgejo {
        forge: number,
        bot_login: b"kit".as_slice().into(),
        bot_email: b"kit@example.invalid".as_slice().into(),
        admin_name: b"kit-admin".as_slice().into(),
        api_name: b"kit-api".as_slice().into(),
        git_name: b"kit-git".as_slice().into(),
        orgs: Box::new([]),
        org_owner: None,
        person: None,
        adopted: Box::new([]),
        listener: None,
        word: b"kit".as_slice().into(),
        limits: ForgejoLimits {
            orgs: 8,
            repositories: 8,
            reachable: 4,
            files: 1,
            file_bytes: 4096,
            deadline: Duration::from_secs(120),
            copy_deadline: Duration::from_secs(1800),
            backoff: Duration::from_millis(100),
            backoff_max: Duration::from_secs(5),
        },
    }
}

fn forge_of(kind: Kind) -> Forge {
    Forge {
        kind,
        address: skein_io::Addr::Ip(([127, 0, 0, 1], 3001).into()),
        transport: Transport::Plaintext { name: None },
    }
}

fn setup(id: u32, name: &[u8]) -> Setup {
    Setup {
        id,
        name: name.into(),
        default: b"main".as_slice().into(),
        tree: Box::new([]),
        labels: Box::new([]),
        checks: Checks {
            sequence: None,
            head_pace: Box::new([]),
            cues: Box::new([]),
            contexts: Box::new([]),
            latency_min: Duration::from_secs(5),
            latency_max: Duration::from_secs(5),
            silent: 0,
            passes: 1000,
            reruns: 0,
            cue: None,
        },
        workflows: Box::new([]),
        protection: None,
        hooked: false,
    }
}

pub(crate) fn fail(step: Stage, subject: &[u8], why: Why) -> Failure {
    Failure { forge: FORGE, step, subject: subject.into(), why }
}

pub(crate) struct World {
    pub(crate) host: FakeHost,
    pub(crate) domain: fake::Domain,
    pub(crate) env: Env<host::Limits>,
    /// The domain's configuration, for the repositories a world makes.
    pub(crate) config: fake::Config,
    pub(crate) up: Queue<Event>,
    /// The owner's records, by item.
    pub(crate) items: List<(Item, Box<[u8]>)>,
    /// What the host asked of the owner, in order.
    pub(crate) needs: List<Need>,
    next: u64,
}
impl World {
    /// Accounts `ai` (1, an organization) and `other` (2); repositories `ai/kit` (id 2),
    /// `ai/other` (3) and `other/x` (4); forge 4 configured.
    pub(crate) fn new() -> Self {
        Self::with(given(FORGE))
    }
    pub(crate) fn with(given: Given) -> Self {
        Self::with_forge(forge(given))
    }
    /// The world with a Forgejo as forge 4, and the users `ann` (1), `root` (2, an administrator)
    /// and `bob` (3), each with the tokens of their name and an `-api` or `-git` ending.
    pub(crate) fn forgejo() -> Self {
        let users = [(b"ann".as_slice(), false), (b"root", true), (b"bob", false)];
        Self::forgejo_as(forgejo_given(FORGE), &users)
    }
    /// The world with a Forgejo of this given as forge 4, and these users in order, each with
    /// the tokens of their name and an `-api` or `-git` ending.
    pub(crate) fn forgejo_as(given: Forgejo, users: &[(&[u8], bool)]) -> Self {
        let mut world = Self::with_forge(forge_of(Kind::Forgejo(given)));
        fake::users::enable(&mut world.domain, fake::users::Limits { users: 4, tokens: 8, orgs: 4, name_bytes: 32 })
            .expect("users");
        for (login, admin) in users {
            let id = fake::users::user(&mut world.domain, login, *admin).expect("a user");
            for kind in [b"api".as_slice(), b"git"] {
                let secret = skein_lib::bytes::concat(&[login, b"-", kind]);
                fake::users::token(&mut world.domain, id, kind, &secret).expect("a token");
            }
        }
        world
    }
    fn with_forge(forge: Forge) -> Self {
        let limits = limits();
        let config = fake::Config {
            limits: fake::Limits { repositories: 8, users: 8, ..fake::Limits::TEST },
            ..fake::Config::test()
        };
        let mut domain = fake::Domain::new(&config, 1);
        fake::enable(
            &mut domain,
            apps::Limits {
                accounts: 4,
                apps: 4,
                installations: 6,
                listed: 4,
                news: 16,
                permissions: 16,
                name_bytes: 32,
            },
        )
        .expect("apps");
        assert_eq!(fake::account(&mut domain, b"ai", true), Ok(1));
        assert_eq!(fake::account(&mut domain, b"other", false), Ok(2));
        for (id, repository) in [(2, b"ai/kit".as_slice()), (3, b"ai/other"), (4, b"other/x")] {
            fake::repository(&mut domain, &config, setup(id, repository));
        }
        let mut world = Self {
            host: FakeHost::new(&limits, &config, 7),
            domain,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            config,
            up: Queue::uncapped(),
            items: List::uncapped(),
            needs: List::uncapped(),
            next: 0,
        };
        world.request(Request::Add(forge));
        world
    }
    pub(crate) fn request(&mut self, request: Request) {
        self.host.down(&self.env, &mut self.domain, request, &mut self.up);
    }
    /// The clock, in seconds from the start.
    pub(crate) fn at(&mut self, secs: u64) {
        self.env.now = Time::from_nanos(secs.checked_mul(1_000_000_000).expect("small time"));
    }
    /// An App `slug` of `ai`, acting as user 60: its id and conversion code.
    pub(crate) fn app(&mut self, slug: &[u8]) -> (u64, Secret) {
        self.host.make_app(&self.env, &mut self.domain, 1, slug, 60).expect("an App")
    }
    pub(crate) fn set(&mut self, item: Item, bytes: &[u8]) {
        self.forget(item);
        self.items.push((item, bytes.into())).expect("room");
    }
    pub(crate) fn forget(&mut self, item: Item) {
        let mut kept = List::uncapped();
        for (held, bytes) in &self.items {
            if *held != item {
                kept.push((*held, bytes.clone())).expect("room");
            }
        }
        self.items = kept;
    }
    pub(crate) fn get(&self, item: Item) -> Option<&[u8]> {
        for (held, bytes) in &self.items {
            if *held == item {
                return Some(bytes);
            }
        }
        None
    }
    /// Records App `app` as the kept App: its id and key.
    pub(crate) fn keep(&mut self, app: u64) {
        self.set(Item::AppId, &app.to_le_bytes());
        self.set(Item::AppKey, FakeHost::key(app).expose());
    }
    /// Starts the plan and answers its needs from the records until it ends; the end.
    pub(crate) fn play(&mut self, plan: Plan) -> Event {
        let run = self.begin(plan);
        self.finish(run).expect("the plan ends")
    }
    pub(crate) fn begin(&mut self, plan: Plan) -> Token {
        self.next = self.next.checked_add(1).expect("few runs");
        let run = Token::new(self.next);
        self.request(Request::Run { run, plan });
        run
    }
    /// Answers needs from the records until the run waits no more; its end, if it has one.
    pub(crate) fn finish(&mut self, run: Token) -> Option<Event> {
        while let Some(event) = self.up.pop() {
            match event {
                Event::Need { run: from, need } => {
                    assert_eq!(from, run);
                    let answer = match &need {
                        Need::Read(item) => match self.get(*item) {
                            Some(bytes) => Answer::Read(Some(Secret::new(bytes.into()))),
                            None => Answer::Read(None),
                        },
                        Need::Write { item, bytes } => {
                            self.set(*item, bytes.expose());
                            Answer::Written
                        }
                    };
                    self.needs.push(need).expect("room");
                    self.request(Request::Answer { run, answer });
                }
                end @ (Event::Done { .. } | Event::Stop { .. } | Event::Closed) => return Some(end),
                Event::Said { .. } => {}
            }
        }
        None
    }
    /// App `app`'s hook.
    pub(crate) fn hook(&self, app: u64) -> Option<Box<[u8]>> {
        match self.domain.app(app) {
            Some(stored) => stored.hook.clone(),
            None => None,
        }
    }
    /// The items written so far, in order.
    pub(crate) fn writes(&self) -> Box<[Item]> {
        let mut written = List::uncapped();
        for need in &self.needs {
            if let Need::Write { item, .. } = need {
                written.push(*item).expect("room");
            }
        }
        written.into_boxed()
    }
    pub(crate) fn reads(&self) -> Box<[Item]> {
        let mut read = List::uncapped();
        for need in &self.needs {
            if let Need::Read(item) = need {
                read.push(*item).expect("room");
            }
        }
        read.into_boxed()
    }
}

/// Whether the event is a need of `run`.
pub(crate) fn needs(event: Option<Event>, run: Token) -> bool {
    if let Some(Event::Need { run: from, .. }) = event { from == run } else { false }
}
pub(crate) fn done(event: Event) -> Outcome {
    match event {
        Event::Done { outcome, .. } => outcome,
        other @ (Event::Need { .. } | Event::Stop { .. } | Event::Said { .. } | Event::Closed) => {
            panic!("expected Done, got {other:?}")
        }
    }
}
pub(crate) fn stopped(event: Event) -> Failure {
    match event {
        Event::Stop { failure, .. } => failure,
        other @ (Event::Need { .. } | Event::Done { .. } | Event::Said { .. } | Event::Closed) => {
            panic!("expected Stop, got {other:?}")
        }
    }
}
