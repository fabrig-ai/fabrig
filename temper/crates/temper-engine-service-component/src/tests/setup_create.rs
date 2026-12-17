//! The service's local setup sequence against the shared fake forge's records.
use super::*;
use jig_domain_core::test_access;
use jig_domain_people as people;
use skein_fake_forge_domain as git;
use skein_fake_forge_forgejo as fake;
use skein_forge_kit::{
    fixtures as forge_fixtures,
    pipe::{Cut, Pipe},
};
use skein_lib::ReplyTo;
use skein_lib::stream::Down;

// Room for setup exchanges and overlapping runtime reads on the same fake forge.
const PEER_STREAMS: u32 = 8;
// Socket tokens must not alias the components' owner tokens.
const FIRST_SOCKET: u64 = 1 << 63;

pub(crate) struct Forge {
    pub(super) service: fake::Service,
    env: Env<fake::Limits>,
    pub(super) git: git::Domain,
    pub(super) config: git::Config,
    peers: List<Peer>,
    next_socket: u64,
    only_setup: bool,
    pub(super) requests: List<Box<[u8]>>,
}

struct Peer {
    owner: Token,
    setup: bool,
    socket: Token,
    server: fake::Server,
    pipe: Pipe,
    events: Queue<fake::Event>,
    down: Queue<Down>,
}

impl Peer {
    fn record_requests(&mut self, requests: &mut List<Box<[u8]>>) {
        for line in self.pipe.request_lines() {
            requests.push(Box::from(line.as_slice())).unwrap();
        }
    }

    fn close(mut self, service: &mut fake::Service, env: &Env<fake::Limits>, requests: &mut List<Box<[u8]>>) {
        fake::closed(&mut self.server, service, env, &mut self.events, &mut self.down);
        self.record_requests(requests);
    }
}
impl Forge {
    pub(super) fn new(refuse_file: bool) -> Self {
        Self::with_sources(refuse_file, Box::new([]))
    }
    pub(super) fn with_sources(refuse_file: bool, sources: Box<[fake::Source]>) -> Self {
        let limits = forge_fixtures::fake_limits();
        let config = fake::Config {
            hooks: None,
            base: b"http://127.0.0.1:9".as_slice().into(),
            tokens: List::with_capacity(0),
            users: List::with_capacity(0),
            repositories: List::with_capacity(0),
            max_response_items: 32,
            default_paging_num: 30,
            sources,
            faults: fake::Faults { reset: 0, drop: 0, server_error: 0 },
        };
        let mut service = fake::Service::new(config, &limits, 7).unwrap();
        let store = service.setup_mut();
        let admin = store.account(b"temper-admin", true, b"");
        store.token(
            admin,
            b"handover",
            &[b"write:admin", b"read:user", b"write:organization", b"write:repository"],
            Secret::new(b"test-admin".as_slice().into()),
        );
        store.account(b"owner", true, b"");
        let bot = store.account(b"temper", false, b"temper:bot");
        store.token(
            bot,
            b"temper-api",
            &[b"read:user", b"write:repository"],
            Secret::new(b"test-api".as_slice().into()),
        );
        store.token(
            bot,
            b"temper-git",
            &[b"read:user", b"write:repository"],
            Secret::new(b"test-git".as_slice().into()),
        );
        let mut config = forge_fixtures::fake_config();
        config.latency_min = Duration::ZERO;
        config.latency_max = Duration::ZERO;
        config.limits.repositories = 4;
        config.limits.name_bytes = 512;
        config.limits.content_bytes = if refuse_file { 128 } else { 4096 };
        Self {
            service,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            git: git::Domain::new(&config, 7),
            config,
            peers: List::with_capacity(PEER_STREAMS),
            next_socket: FIRST_SOCKET,
            only_setup: false,
            requests: List::with_capacity(4096),
        }
    }
    fn turn(&mut self, service: &mut crate::Service) {
        while service.engine.as_mut().unwrap().notes.pop().is_some() {}
        self.env.now = self.env.now.checked_add(Duration::from_millis(1)).unwrap();
        let engine = service.engine.as_mut().unwrap();
        engine.env.now = self.env.now;
        advance(engine);
        engine.forge.iterate(self.env.now, Wall::EPOCH);
        self.turn_io(engine);
        self.turn_server(engine);
        for _ in 0_u32..4 {
            root_turn(engine);
        }
        self.service.reclaim();
    }
    pub(super) fn record_requests(&mut self) {
        for peer in self.peers.iter_mut() {
            peer.record_requests(&mut self.requests);
        }
    }
    pub(super) fn idle(&self) -> bool {
        self.peers.is_empty()
    }
    fn setup_idle(&self) -> bool {
        for peer in &self.peers {
            if peer.setup {
                return false;
            }
        }
        true
    }
    fn peer_index(&self, setup: bool, entity: Token) -> Option<u32> {
        for index in 0..self.peers.len() {
            let peer = self.peers.get(index).unwrap();
            if peer.setup == setup && (peer.socket == entity || peer.owner == entity) {
                return Some(index);
            }
        }
        None
    }
    /// Close the old service's streams at a crash without resetting the fake forge's repositories.
    pub(super) fn disconnect(&mut self) {
        while let Some(peer) = self.peers.swap_remove(0) {
            peer.close(&mut self.service, &self.env, &mut self.requests);
        }
        self.service.reclaim();
    }
    pub(super) fn turn_io(&mut self, engine: &mut crate::engine::Engine) {
        for setup in [true, false] {
            if self.only_setup && !setup {
                continue;
            }
            let io = if setup { &mut engine.setup.io } else { &mut engine.forge.io };
            let mut pending = List::with_capacity(32);
            while let Some(request) = io.pop() {
                pending.push(request).unwrap();
            }
            for request in pending.into_boxed() {
                match request {
                    skein_io::Request::Connect { owner, .. } => {
                        assert!(self.peer_index(setup, owner).is_none(), "one live stream per owner");
                        let socket = Token::new(self.next_socket);
                        self.next_socket = self.next_socket.checked_add(1).expect("fixture socket space");
                        let mut peer = Peer {
                            owner,
                            setup,
                            socket,
                            server: fake::Server::new(socket, &self.env.limits).unwrap(),
                            pipe: Pipe::new(7, Cut::Never),
                            events: Queue::with_capacity(8),
                            down: Queue::with_capacity(32),
                        };
                        fake::start(&mut peer.server, &mut self.service, &self.env, &mut peer.events, &mut peer.down);
                        assert!(self.peers.push(peer).is_ok(), "room for the forge fixture's active streams");
                        for event in
                            [skein_io::Event::Connecting { owner, socket }, skein_io::Event::Connected { owner }]
                        {
                            if setup {
                                engine.setup.up(event);
                            } else {
                                engine.forge.up(event);
                            }
                        }
                    }
                    skein_io::Request::Stream { stream, down } => {
                        let index = self.peer_index(setup, stream).expect("the sending stream is open");
                        let peer = self.peers.get_mut(index).unwrap();
                        assert_eq!(peer.socket, stream);
                        peer.pipe.client_down(down);
                    }
                    skein_io::Request::Close { entity }
                    | skein_io::Request::CloseAfterFlush { entity }
                    | skein_io::Request::Abort { entity } => {
                        let index = self.peer_index(setup, entity).expect("the closing stream is open");
                        let peer = self.peers.swap_remove(index).unwrap();
                        let owner = peer.owner;
                        peer.close(&mut self.service, &self.env, &mut self.requests);
                        if setup {
                            engine.setup.up(skein_io::Event::Closed { owner });
                        } else {
                            engine.forge.up(skein_io::Event::Closed { owner });
                        }
                    }
                    skein_io::Request::Listen { .. }
                    | skein_io::Request::Bind { .. }
                    | skein_io::Request::Reject { .. }
                    | skein_io::Request::Output { .. }
                    | skein_io::Request::Spawn { .. }
                    | skein_io::Request::SpawnAlone { .. }
                    | skein_io::Request::SpawnMeasured { .. }
                    | skein_io::Request::Signal { .. }
                    | skein_io::Request::Usage { .. }
                    | skein_io::Request::Window { .. } => panic!("unexpected forge io request"),
                }
            }
        }
    }
    pub(super) fn turn_server(&mut self, engine: &mut crate::engine::Engine) {
        for peer in self.peers.iter_mut() {
            if self.only_setup && !peer.setup {
                continue;
            }
            let server = &mut peer.server;
            fake::resume_with_domain(
                server,
                &mut self.service,
                fake::Hosted { domain: &mut self.git, config: &self.config },
                &self.env,
                &mut peer.events,
                &mut peer.down,
            );
            let _head = server.take_head();
            while let Some(down) = peer.down.pop() {
                peer.pipe.server_down(down);
            }
            if let Some(up) = peer.pipe.server_up() {
                fake::up_with_domain(
                    server,
                    &mut self.service,
                    fake::Hosted { domain: &mut self.git, config: &self.config },
                    &self.env,
                    up,
                    &mut peer.events,
                    &mut peer.down,
                );
            }
            let _head = server.take_head();
            if let Some(up) = peer.pipe.client_up() {
                let event = skein_io::Event::Stream { owner: peer.owner, up };
                if peer.setup {
                    engine.setup.up(event);
                } else {
                    engine.forge.up(event);
                }
            }
            while let Some(event) = peer.events.pop() {
                match event {
                    fake::Event::Domain(event) => {
                        let mut replies = Queue::uncapped();
                        let env = Env { now: self.env.now, wall: Wall::EPOCH, limits: self.config.clone() };
                        git::step(&mut self.git, &env, event, &mut replies);
                        git::fire(&mut self.git, &env, &mut replies);
                        while let Some(reply) = replies.pop() {
                            if let git::Request::Reply { .. } = reply {
                                fake::down(
                                    server,
                                    &mut self.service,
                                    &self.env,
                                    reply,
                                    &mut peer.events,
                                    &mut peer.down,
                                );
                            }
                        }
                        let _head = server.take_head();
                        self.git.reclaim();
                    }
                    fake::Event::Close => {
                        fake::closed(server, &mut self.service, &self.env, &mut peer.events, &mut peer.down);
                    }
                    fake::Event::Closed => {}
                }
            }
        }
    }
}
/// The bot the plans answer as, kept as `Check` keeps it.
const BOT: u64 = 42;
fn keep_access(store: &mut crate::store::Store) {
    for (item, bytes) in [
        (Item::AdminToken, b"test-admin".as_slice()),
        (Item::ApiToken, b"test-api"),
        (Item::GitToken, b"test-git"),
        (Item::WebhookSecret, b"test-hook"),
    ] {
        kept_record(store, 1, item, bytes);
    }
    kept_record(store, 1, Item::User, &BOT.to_le_bytes());
}
/// A configured local Forgejo whose plans the test plays: every request the layer makes of them is held.
fn configured() -> crate::Service {
    let mut config = local_config(true, false);
    config.setup[0].entry.asked = true;
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    let mut store = fixtures::records_store();
    keep_access(&mut store);
    let endpoints = fixtures::configured_endpoints(&config, fixtures::forge_runtime()).unwrap();
    let mut service =
        fixtures::configured_prepared_with_store(config, &fixtures::seeds(), None, endpoints, Some(256), Some(store))
            .unwrap();
    service.engine.as_mut().unwrap().box_link = crate::route::box_link::Link::new(256, true);
    service.engine.as_mut().unwrap().setup.lifecycle.local_mut(1).unwrap().pending = false;
    // Bind is covered independently by setup_bound_webhook; use the checked configured listener.
    service.engine.as_mut().unwrap().setup.waiting_for_webhooks = false;
    service.engine.as_mut().unwrap().setup.script = Some(Queue::uncapped());
    while service.engine.as_mut().unwrap().forge.io.pop().is_some() {}
    restore_local(&mut service);
    service
}
/// The access the fake Forgejo issued, for the tests that still run against it.
fn keep_access_on(store: &mut crate::store::Store, forge: &Forge) {
    for (item, bytes) in [
        (Item::AdminToken, b"test-admin".as_slice()),
        (Item::ApiToken, b"test-api"),
        (Item::GitToken, b"test-git"),
        (Item::WebhookSecret, b"test-hook"),
    ] {
        kept_record(store, 1, item, bytes);
    }
    kept_record(store, 1, Item::User, &forge.service.setup().find(b"temper").unwrap().id.to_le_bytes());
}
/// A configured local Forgejo whose plans run against the fake Forgejo.
fn configured_on(forge: &Forge) -> crate::Service {
    let mut config = local_config(true, false);
    config.setup[0].entry.asked = true;
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    let mut store = fixtures::records_store();
    keep_access_on(&mut store, forge);
    let endpoints = fixtures::configured_endpoints(&config, fixtures::forge_runtime()).unwrap();
    let mut service =
        fixtures::configured_prepared_with_store(config, &fixtures::seeds(), None, endpoints, Some(256), Some(store))
            .unwrap();
    service.engine.as_mut().unwrap().box_link = crate::route::box_link::Link::new(256, true);
    service.engine.as_mut().unwrap().setup.lifecycle.local_mut(1).unwrap().pending = false;
    service.engine.as_mut().unwrap().setup.waiting_for_webhooks = false;
    while service.engine.as_mut().unwrap().forge.io.pop().is_some() {}
    restore_local(&mut service);
    service
}
/// The test's side of the plans: each run the layer starts is answered with the plan's end, as
/// `skein-forge-setup` holds it, and the forge component's start with Connected. The plans are kept in order.
struct Player {
    plans: List<host::Plan>,
    /// A Create's end: made, or stopped at a step.
    create: Option<reconcile::Failure>,
    tick: u64,
}
impl Player {
    fn new() -> Self {
        Self { plans: List::uncapped(), create: None, tick: 1 }
    }
    fn end(&self, run: Token, plan: &host::Plan) -> host::Event {
        match plan {
            host::Plan::Create { .. } => match &self.create {
                Some(failure) => host::Event::Stop { run, failure: failure.clone() },
                None => host::Event::Done {
                    run,
                    outcome: reconcile::Outcome::Created {
                        id: core::num::NonZeroU64::new(1).unwrap(),
                        branch: b"main".as_slice().into(),
                    },
                },
            },
            host::Plan::Manifest { .. }
            | host::Plan::Convert { .. }
            | host::Plan::Paste { .. }
            | host::Plan::Install { .. }
            | host::Plan::Accept { .. }
            | host::Plan::Reconcile { .. }
            | host::Plan::Check { .. }
            | host::Plan::TakeOver { .. }
            | host::Plan::Adopt { .. }
            | host::Plan::Copy { .. }
            | host::Plan::Reachable { .. }
            | host::Plan::WelcomeRepository { .. } => {
                host::Event::Done { run, outcome: reconcile::Outcome::Nothing }
            }
        }
    }
    fn turn(&mut self, service: &mut crate::Service) {
        while service.engine.as_mut().unwrap().notes.pop().is_some() {}
        self.tick = self.tick.checked_add(1).unwrap();
        let engine = service.engine.as_mut().unwrap();
        engine.env.now = Time::from_nanos(self.tick.checked_mul(1_000_000).unwrap());
        let starts = engine.forge.starts.len();
        advance(engine);
        engine.forge.iterate(engine.env.now, Wall::EPOCH);
        while engine.forge.io.pop().is_some() {}
        for _ in 0_u32..4 {
            root_turn(engine);
        }
        let script = engine.setup.script.as_mut().expect("scripted plans");
        let mut ends = List::uncapped();
        while let Some(request) = script.pop() {
            if let host::Request::Run { run, plan } = request {
                ends.push(self.end(run, &plan)).unwrap();
                self.plans.push(plan).unwrap();
            }
        }
        for end in ends.into_boxed() {
            engine.setup.above.push(end);
        }
        if engine.forge.starts.len() > starts {
            engine.forge.above.push(skein_forge_connection::Event::Connected { forge: 1 });
        }
    }
    fn settle(&mut self, service: &mut crate::Service) {
        for _ in 0_u32..4_000 {
            self.turn(service);
            let engine = service.engine.as_ref().unwrap();
            if engine.setup.runs.is_empty() && (connected(engine) || failed(engine)) {
                return;
            }
        }
        panic!("local setup did not settle: {:?}", service.engine.as_ref().unwrap().domain.forge_connection(1));
    }
    fn created(&self) -> List<&host::Plan> {
        let mut found = List::uncapped();
        for plan in &self.plans {
            if let host::Plan::Create { .. } = plan {
                found.push(plan).unwrap();
            }
        }
        found
    }
}
/// Files as paths and contents.
type Files = List<(Box<[u8]>, Box<[u8]>)>;
/// The one Create's files, in the order the plan commits them.
fn create_files(player: &Player, org: &[u8], repository: &[u8]) -> Files {
    let created = player.created();
    assert_eq!(created.len(), 1, "one Create: {:?}", player.plans);
    let host::Plan::Create { forge: 1, org: asked_org, repository: asked, files } = created.get(0).unwrap() else {
        panic!("a Create")
    };
    assert_eq!((asked_org.as_ref(), asked.as_ref()), (org, repository));
    let mut found = List::uncapped();
    for file in files {
        found.push((file.path.clone(), file.content.clone())).unwrap();
    }
    found
}
fn ask(service: &mut crate::Service, number: u64) {
    ask_copy(service, number, false);
}
fn ask_copy(service: &mut crate::Service, number: u64, playground: bool) {
    ask_first(
        service,
        number,
        domain::SetUpFirst::Empty {
            playground,
            sample: false,
            org: if playground { b"playground".as_slice().into() } else { b"work".as_slice().into() },
            repository: if playground { b"widget".as_slice().into() } else { b"hello".as_slice().into() },
        },
    );
}
fn ask_first(service: &mut crate::Service, number: u64, first: domain::SetUpFirst) {
    let engine = service.engine.as_mut().unwrap();
    engine.step(root::Event::Forge(Box::new(domain::Event::Connection {
        forge: 1,
        state: domain::Connection::SetUpFailed { why: b"retry".as_slice().into() },
    })));
    engine.step(root::Event::Forge(Box::new(domain::Event::Application {
        role: None,
        carried: None,
        request: Token::new(number),
        token: Token::new(number.checked_add(1).unwrap()),
        retention: Duration::from_secs(60),
        ask: domain::Ask::SetUp { forge: domain::Making::Kept(1), first },
    })));
    // Drive the root's journal seam, including its child continuations.
    for _ in 0_u32..256 {
        root_turn(engine);
        while let Some(io) = engine.take_place_io() {
            match io {
                crate::PlaceIo::Choose { request } => engine.place_port(request, Some(9)),
                crate::PlaceIo::Write { forge, setup, .. } => engine.place_file(forge, Ok(*setup)),
                crate::PlaceIo::Read { .. } => panic!("a fresh forge writes its setup"),
            }
        }
        if engine.box_link.write.is_some() {
            break;
        }
    }
    assert!(engine.box_link.write.is_some(), "admitted intent reaches routing: {:?}", engine.domain.forges());
    engine.box_link.write.take().expect("start line");
    let mut out = Queue::with_capacity(3);
    engine.box_link.read(b"started 1\n", &mut out);
    crate::route::box_link::drain(engine, &mut out);
    read_handover(service);
}
fn read_handover(service: &mut crate::Service) {
    let read = service.take_handover_read().unwrap();
    service.handover_read(1, read.run, Ok(None));
}
// What a Create does on the forge (its org, private repository, access, hook and bot-authored commits after the
// forge's README, resumed after a refused file) is skein's: skein/tests/forge/setup's create stories and
// skein-forge-setup's create tests. temper's part is the plans it starts, their files, and what it makes of
// their ends.
#[test]
fn reconcile_then_create_then_connect_makes_the_first_repository_and_bot_workflow() {
    let mut service = configured();
    ask(&mut service, 91);
    let mut player = Player::new();
    player.settle(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(!failed(engine), "{:?}: {:?}", engine.domain.forge_connection(1), player.plans);
    assert_eq!(engine.domain.forges().rows[0].first.as_ref().unwrap().state, domain::FirstState::Made { id: 1 });
    assert!(connected(engine));
    let (mut reconcile, mut create) = (None, None);
    for (at, plan) in player.plans.iter().enumerate() {
        if let host::Plan::Reconcile { forge: 1, .. } = plan {
            reconcile = reconcile.or(Some(at));
        }
        if let host::Plan::Create { .. } = plan {
            create = create.or(Some(at));
        }
    }
    assert!(reconcile.unwrap() < create.unwrap(), "reconcile before create: {:?}", player.plans);
    let files = create_files(&player, b"work", b"hello");
    assert_eq!(
        files.as_slice(),
        &[(
            Box::from(temper_forge_setup::STARTER_PATH),
            temper_forge_setup::starter_workflow(b"temper-host").unwrap()
        )]
    );
}
#[test]
fn no_first_intent_reconciles_and_connects_without_create() {
    let mut service = configured();
    lifecycle::started(service.engine.as_mut().unwrap(), 1);
    read_handover(&mut service);
    let mut player = Player::new();
    player.settle(&mut service);
    assert!(service.engine.as_ref().unwrap().domain.forges().rows[0].first.is_none());
    assert!(player.created().is_empty(), "no Create: {:?}", player.plans);
    assert!(connected(service.engine.as_ref().unwrap()));
}
#[test]
fn a_file_stop_names_the_step_and_a_second_ask_finishes_once() {
    let mut service = configured();
    ask(&mut service, 91);
    let mut player = Player::new();
    player.create = Some(reconcile::Failure {
        forge: 1,
        step: reconcile::Stage::File,
        subject: Box::from(temper_forge_setup::STARTER_PATH),
        why: reconcile::Why::Refused(413),
    });
    player.settle(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.forge.starts.is_empty());
    assert_eq!(
        engine.domain.forges().rows[0].first.as_ref().unwrap().state,
        domain::FirstState::Failed { step: domain::CreateStep::File }
    );
    assert_eq!(
        engine.domain.forge_connection(1),
        domain::Connection::SetUpFailed { why: b"making work/hello: File (Refused(413))".as_slice().into() }
    );
    player.create = None;
    ask(&mut service, 93);
    let mut again = Player::new();
    again.settle(&mut service);
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forges().rows[0].first.as_ref().unwrap().state,
        domain::FirstState::Made { id: 1 },
        "{:?}",
        service.engine.as_ref().unwrap().domain.forge_connection(1)
    );
    assert!(connected(service.engine.as_ref().unwrap()));
    // The second ask makes the same repository with the same files; the plan resumes past the forge's README.
    assert_eq!(
        create_files(&again, b"work", b"hello").as_slice(),
        &[(
            Box::from(temper_forge_setup::STARTER_PATH),
            temper_forge_setup::starter_workflow(b"temper-host").unwrap()
        )]
    );
}

fn root_turn(engine: &mut crate::engine::Engine) {
    // These asks enter at the setup routing seam; the root's application
    // acknowledgement is exercised separately in the root setup tests.
    let mut events = Queue::with_capacity(engine.events.len());
    while let Some(event) = engine.events.pop() {
        if let root::Event::Forge(forge) = &event
            && let domain::Event::SetUpAnswered { .. } = forge.as_ref()
        {
            continue;
        }
        events.push(event);
    }
    while let Some(event) = events.pop() {
        engine.events.push(event);
    }
    crate::engine::iterate(engine, engine.env.now, Wall::EPOCH);
}

fn connected(engine: &crate::engine::Engine) -> bool {
    match engine.domain.forge_connection(1) {
        domain::Connection::Connected { .. } => true,
        domain::Connection::NotConnected
        | domain::Connection::NotSetUp
        | domain::Connection::SettingUp { .. }
        | domain::Connection::SetUpFailed { .. }
        | domain::Connection::Connecting
        | domain::Connection::Stopped { .. } => false,
    }
}
fn failed(engine: &crate::engine::Engine) -> bool {
    match engine.domain.forge_connection(1) {
        domain::Connection::SetUpFailed { .. } => true,
        domain::Connection::NotConnected
        | domain::Connection::NotSetUp
        | domain::Connection::SettingUp { .. }
        | domain::Connection::Connected { .. }
        | domain::Connection::Connecting
        | domain::Connection::Stopped { .. } => false,
    }
}

#[test]
fn playground_create_copies_the_fake_source_beside_the_starter_and_keeps_forgejos_readme() {
    let mut service = configured();
    ask_copy(&mut service, 91, true);
    let mut player = Player::new();
    player.settle(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(connected(engine), "{:?}", engine.domain.forge_connection(1));
    assert!(engine.domain.forges().rows[0].first.as_ref().unwrap().playground);
    assert_eq!(
        create_files(&player, b"playground", b"widget").as_slice(),
        &[
            (Box::from(temper_forge_setup::STARTER_PATH), temper_forge_setup::starter_workflow(b"temper-host").unwrap()),
            (Box::from(temper_forge_setup::PLAYGROUND_PATH), Box::from(temper_forge_setup::PLAYGROUND_MAIN)),
        ]
    );
}

#[test]
fn sample_create_commits_hello_tests_and_workflow_in_order_after_forgejos_readme() {
    let mut service = configured();
    ask_first(
        &mut service,
        91,
        domain::SetUpFirst::Empty {
            org: b"work".as_slice().into(),
            repository: b"hello".as_slice().into(),
            playground: false,
            sample: true,
        },
    );
    let mut player = Player::new();
    player.settle(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(connected(engine), "{:?}", engine.domain.forge_connection(1));
    let first = engine.domain.forges().rows[0].first.clone().unwrap();
    assert_eq!(first.state, domain::FirstState::Made { id: 1 });
    assert!(first.sample);
    // The plan commits its files in order, each with its "Add" message, after the forge's README (skein's).
    assert_eq!(
        create_files(&player, b"work", b"hello").as_slice(),
        &[
            (Box::from(temper_forge_setup::SAMPLE_HELLO_PATH), Box::from(temper_forge_setup::SAMPLE_HELLO)),
            (Box::from(temper_forge_setup::SAMPLE_TEST_PATH), Box::from(temper_forge_setup::SAMPLE_TEST)),
            (Box::from(temper_forge_setup::STARTER_PATH), temper_forge_setup::sample_workflow(b"temper-host").unwrap()),
        ]
    );
}

#[test]
fn playground_takes_precedence_over_sample_in_create() {
    let mut service = configured();
    ask_first(
        &mut service,
        91,
        domain::SetUpFirst::Empty {
            org: b"playground".as_slice().into(),
            repository: b"widget".as_slice().into(),
            playground: true,
            sample: true,
        },
    );
    let mut player = Player::new();
    player.settle(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(connected(engine), "{:?}", engine.domain.forge_connection(1));
    assert_eq!(
        create_files(&player, b"playground", b"widget").as_slice(),
        &[
            (Box::from(temper_forge_setup::STARTER_PATH), temper_forge_setup::starter_workflow(b"temper-host").unwrap()),
            (Box::from(temper_forge_setup::PLAYGROUND_PATH), Box::from(temper_forge_setup::PLAYGROUND_MAIN)),
        ]
    );
}

#[path = "setup_making.rs"]
mod making_tests;

#[test]
fn deferred_setups_connect_without_create_or_a_first_repository() {
    for (first, starts_with) in [
        (domain::SetUpFirst::Nothing, domain::StartsWith::Nothing),
        (
            domain::SetUpFirst::Copies {
                addresses: Box::new([Box::from(b"https://source.example/owner/repo".as_slice())]),
            },
            domain::StartsWith::Copies {
                addresses: Box::new([Box::from(b"https://source.example/owner/repo".as_slice())]),
            },
        ),
    ] {
        let mut service = configured();
        let mut record = runtime_record(domain::Kind::Forgejo, domain::Mode::Owned);
        record.number = 1;
        let engine = service.engine.as_mut().unwrap();
        engine.step(root::Event::Forge(Box::new(domain::Event::Restore { record: domain::Stored::Forge(record) })));
        {
            ask_first(&mut service, 91, first.clone());
            let mut player = Player::new();
            player.settle(&mut service);
            let engine = service.engine.as_ref().unwrap();
            let row = engine.domain.forges().rows[0].clone();
            assert!(connected(engine));
            assert_eq!(row.first, None);
            assert_eq!(row.starts_with, starts_with);
            assert!(engine.setup.runs.is_empty());
            assert!(player.created().is_empty(), "no Create: {:?}", player.plans);
        }
    }
}

#[path = "setup_places.rs"]
mod places_tests;

fn fresh_owned() -> crate::Service {
    fresh_with_places(false, false)
}
fn fresh_with_places(provider: bool, playground: bool) -> crate::Service {
    fresh_with_programs(provider, playground, None, None)
}
fn fresh_with_programs(
    provider: bool,
    playground: bool,
    forgejo: Option<Box<[u8]>>,
    runner: Option<Box<[u8]>>,
) -> crate::Service {
    let mut config = fixtures::engine();
    config.owned_forgejo = forgejo;
    config.owned_runner = runner;
    // Adoption carries seven forge options and their resource name.
    config.jig.limits.core.authority.segments = 7;
    config.jig.limits.core.people.amendment_bytes = 512;
    fixtures::fill_files(&mut config);
    let project_owner = config.jig.owners[0].clone();
    let mut owner = project_owner.clone();
    owner.project = 0;
    config.jig.owners = Box::new([owner, project_owner]);
    config.setups = Box::new([]);
    if provider || playground {
        config.directories = jig_protocol_config::Directories::given(b"/config", b"/data", b"/cache").unwrap();
    }
    if playground {
        config.demo = Some(crate::settings::Demo {
            provider: 1,
            story: domain::playground_story::Story::widget(),
            cues: Box::new([]),
            key_file: b"/data/demo/llm.key".as_slice().into(),
        });
    }
    if provider {
        let mut provider = crate::tests::provider::configuration();
        provider.provider.clients = Box::new([]);
        provider.provider.addresses = Box::new([1]);
        config.jig.clients.provider = Some(provider.provider);
        let files = core::mem::replace(&mut config.files.entries, List::uncapped());
        for file in files.into_boxed() {
            config.files.entries.push(file).unwrap();
        }
        for (path, bytes) in provider.files {
            if path.as_ref() == b"provider.key" {
                config.files.entries.push((path, bytes)).unwrap();
            }
        }
        config.clients.public = Some(crate::startup::application::Origin {
            scheme: crate::startup::application::Scheme::Https,
            host: b"temper.example.com".as_slice().into(),
            port: None,
            name: b"temper.example.com".as_slice().into(),
        });
        config.clients.listener = jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 3000).into()));
        config.webhooks = Some(skein_forge_connection::hooks::Webhooks {
            listener: skein_io::Addr::Ip(([127, 0, 0, 1], 3001).into()),
        });
        let first = config.jig.llm.providers.first_mut().expect("world provider");
        first.sign_in = Some(jig_protocol_config::llm::Registration {
            issuer: b"https://issuer.example".as_slice().into(),
            client: b"client".as_slice().into(),
            scopes: Box::new([b"openid".as_slice().into()]),
            name_hint: None,
            authorization: b"https://issuer.example/authorize".as_slice().into(),
            token: b"https://issuer.example/token".as_slice().into(),
            revocation: None,
            keys: b"https://issuer.example/keys".as_slice().into(),
            endpoint_transport: jig_protocol_config::llm::Transport::Plaintext,
            must_grant: Box::new([]),
            resource: None,
            redirect_path: b"/callback".as_slice().into(),
            redirect_port: Some(3002),
        });
    }

    // This world supplies the redirect reservation without driving an LLM sign-in host.
    let places = if provider { Some(crate::places::Places::new(&config)) } else { None };
    if provider {
        config.jig.llm.providers.first_mut().unwrap().sign_in = None;
    }
    let io = config.jig.limits.io;
    let endpoints = crate::forge::prepare(&config, List::with_capacity(0)).unwrap();
    let mut service =
        crate::Service::prepared(config, &fixtures::seeds(), None, endpoints, io, Some(256), None).unwrap();
    if let Some(places) = places {
        service.engine.as_mut().unwrap().places = Some(places);
    }
    service.engine.as_mut().unwrap().store = fixtures::memory_store();
    restore_local(&mut service);
    assert!(service.engine.as_ref().unwrap().domain.forges().rows.is_empty());
    service
}

fn owner_reply(service: &mut crate::Service, input: root::PartyInput) -> jig_domain_people::Reply {
    let engine = service.engine.as_mut().unwrap();
    engine.step(root::Event::Party(input));
    let mut answer = None;
    for _ in 0_u32..256 {
        while engine.notes.pop().is_some() {}
        while let Some(event) = engine.events.pop() {
            engine.step(event);
        }
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        while let Some(request) = engine.requests.pop() {
            if let root::Request::Party(root::PartyRequest::Deliver(root::Delivery::WebReply { reply, .. })) = request {
                assert!(answer.is_none());
                answer = Some(reply);
            } else {
                crate::route::request(engine, request);
            }
        }
        engine.step(root::Event::Resume);
        engine.store.iterate();
        crate::engine::answer(engine);
        engine.domain.reclaim();
        if engine.domain.quiescent()
            && engine.events.is_empty()
            && engine.requests.is_empty()
            && engine.store.host.above.is_empty()
            && engine.store.routed.is_empty()
            && let Some(answer) = answer.take()
        {
            return answer;
        }
    }
    panic!("owner request did not settle after durability")
}

fn sign_owner(service: &mut crate::Service) {
    let reply = owner_reply(
        service,
        root::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(91)),
            identity: people::Identity {
                key: people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
                login: b"deployment-owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
        },
    );
    let people::Reply::SignedIn { person, sign_in, .. } = reply else { panic!("sign in: {reply:?}") };
    assert_eq!((person, sign_in), (1, 1));
}

fn start_owned(service: &mut crate::Service, forge: &Forge) {
    let engine = service.engine.as_mut().unwrap();
    engine.step(root::Event::Forge(Box::new(domain::Event::Application {
        role: Some(people::Role::Owner),
        carried: None,
        request: Token::new(93),
        token: Token::new(94),
        retention: Duration::from_secs(60),
        ask: domain::Ask::SetUp {
            forge: domain::Making::New(domain::ForgeAsk::Owned),
            first: domain::SetUpFirst::Empty {
                playground: false,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
            },
        },
    })));
    for _ in 0_u32..256 {
        root_turn(engine);
        while let Some(io) = engine.take_place_io() {
            match io {
                crate::PlaceIo::Choose { request } => engine.place_port(request, Some(9)),
                crate::PlaceIo::Write { forge, setup, .. } => engine.place_file(forge, Ok(*setup)),
                crate::PlaceIo::Read { .. } => panic!("a fresh forge writes its setup"),
            }
        }
        if engine.box_link.write.is_some()
            && engine.domain.quiescent()
            && engine.events.is_empty()
            && engine.store.host.above.is_empty()
        {
            break;
        }
    }
    assert!(
        engine.domain.quiescent() && engine.events.is_empty() && engine.store.host.above.is_empty(),
        "box start decision settled"
    );
    engine.box_link.write.take().expect("box start");
    let mut out = Queue::with_capacity(3);
    engine.box_link.read(b"started 1\n", &mut out);
    crate::route::box_link::drain(engine, &mut out);
    keep_access_on(&mut engine.store, forge);
    let read = service.take_handover_read().expect("owned box handover");
    service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
}

pub(crate) fn set_up_owner() -> (Forge, crate::Service) {
    let mut forge = Forge::new(false);
    let mut service = fresh_owned();
    sign_owner(&mut service);
    start_owned(&mut service, &forge);
    for _ in 0_u32..2000 {
        if let Some(remove) = service.take_handover_removal() {
            service.handover_removed(remove.forge, remove.run, Ok(()));
        }
        forge.turn(&mut service);
        let engine = service.engine.as_ref().unwrap();
        if connected(engine) && engine.setup.runs.is_empty() {
            break;
        }
    }
    forge.record_requests();
    let engine = service.engine.as_ref().unwrap();
    assert!(connected(engine), "{:?}", engine.domain.forge_connection(1));
    let mut person_read = false;
    for line in forge.requests.as_slice() {
        person_read |= line.starts_with(b"GET /api/v1/users/owner ");
    }
    assert!(person_read, "reconcile reads the configured forge account");
    assert_owner_link(&mut service, &forge);
    (forge, service)
}

fn assert_owner_link(service: &mut crate::Service, forge: &Forge) {
    let rows = fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge);
    let mut link = None;
    for row in &rows {
        if let root::Record::Forge { row } = row
            && let domain::Stored::Forge(record) = row.as_ref()
            && record.number == 1
        {
            link = record.person;
        }
    }
    assert_eq!(
        link,
        Some(domain::Link { person: 1, user: forge.service.setup().find(b"owner").unwrap().id }),
        "setup must durably link the signed-in sole owner before approval eligibility"
    );
}

pub(crate) fn adopt_first(forge: &mut Forge, service: &mut crate::Service) {
    // Hold the connector's idle stream while the setup host probes adoption access.
    forge.only_setup = true;
    let request = root::Application::Forge(domain::Ask::Adopt(domain::Adoption {
        project: 1,
        home: true,
        forge: 1,
        host: b"127.0.0.1:9".as_slice().into(),
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        prefix: b"temper".as_slice().into(),
        role: domain::Role::Owned,
        landing: b"main".as_slice().into(),
        ci: true,
        checks: Box::new([]),
    }));
    service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(95)),
        sign_in: 1,
        key: [95; 16],
        digest: [95; 32],
        scope: jig_domain_people::ApplicationScope::Project(1),
        request,
        carried: None,
    }));
    let mut probing = false;
    for _ in 0_u32..2000 {
        forge.turn(service);
        probing |= !service.engine.as_ref().unwrap().setup.runs.is_empty();
        if probing && service.engine.as_ref().unwrap().setup.runs.is_empty() && forge.setup_idle() {
            break;
        }
    }
    assert!(probing, "adoption probes current access");
    assert!(service.engine.as_ref().unwrap().setup.runs.is_empty() && forge.setup_idle(), "adoption probe settled");
    forge.only_setup = false;
    for _ in 0_u32..2000 {
        forge.turn(service);
        if service.engine.as_ref().unwrap().domain.adopted_ids(1).as_ref() == [1] {
            return;
        }
    }
    panic!("first repository adopted");
}

fn approval_value(people: u32) -> domain::settings::Value {
    use domain::settings::{LandingRule, RuleApproval, RuleGate, Value};
    Value::Rule(LandingRule {
        sets: Box::new([]),
        pattern: domain::GatePattern {
            segments: Box::new([Box::from(b"forge".as_slice())]),
            last: domain::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([RuleGate { number: 1, blocking: true, freshness: domain::JudgeFreshness::Clean }]),
        approvals: Box::new([RuleApproval { role: 0, people, freshness: domain::JudgeFreshness::Clean }]),
    })
}

fn propose_approval(service: &mut crate::Service, key: u8, against: u32, people: u32) -> jig_domain_people::Reply {
    use jig_domain_core::settings as s;
    let value = approval_value(people);
    let bytes = temper_engine_smith::kinds::encode(&value);
    owner_reply(service, {
        let change = Box::new(s::Proposed {
            against,
            items: Box::new([s::Item {
                setting: s::Setting::Application { kind: 1, scope: 0, number: 1 },
                edit: s::Edit::Set(s::Value::Application(bytes.clone())),
            }]),
            reason: b"Every change gets one owner review; approval survives clean automatic updates.".as_slice().into(),
        });
        root::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: 1,
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::Propose {
                    proposed: jig_domain_contract::ops::Proposed::Settings {
                        against: change.against,
                        digest: [key; 32],
                    },
                    reason: change.reason.clone(),
                    as_holder: false,
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Proposed(change)),
            models: Box::new([]),
            kinds: Box::new([root::KindValue {
                kind: 1,
                scope: 0,
                number: 1,
                value: domain::settings::SizedValue { value, size: u32::try_from(bytes.len()).unwrap() },
            }]),
        }
    })
}

pub(crate) fn pending_approval(service: &mut crate::Service, key: u8, against: u32, required: u32) -> u64 {
    let reply = propose_approval(service, key, against, required);
    let people::Reply::Outcome(people::Outcome::Proposed { proposal, .. }) = reply else {
        panic!("linked owner can propose approval: {reply:?}");
    };
    assert!(
        test_access::core(service.engine.as_ref().unwrap().domain.test_engine())
            .tasks
            .person_proposal(1, proposal)
            .is_some(),
        "pending proposal card"
    );
    proposal
}

pub(crate) fn accept_approval(service: &mut crate::Service, key: u8, proposal: u64) -> people::Reply {
    owner_reply(
        service,
        root::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: 1,
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(0),
                jig_domain_contract::ops::Op::DecideProposal {
                    proposer: people::Proposer::Party(1),
                    proposal,
                    decision: people::ProposalDecision::Accept,
                    running: Some(people::Running::Stays),
                },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        },
    )
}

fn assert_approval_kept(service: &mut crate::Service) {
    let rows = fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge);
    for row in &rows {
        if let root::Record::Forge { row } = row
            && let domain::Stored::Setting(setting) = row.as_ref()
            && setting.key.kind == 1
            && setting.key.number == 1
            && setting.key.scope == 0
            && setting.key.slot == domain::settings::SettingSlot::Change
            && let domain::settings::Edit::Set(value) = &setting.edit
        {
            assert_eq!(value.value, approval_value(1));
            return;
        }
    }
    panic!("effective owner approval rule is durable");
}

#[test]
fn a_fresh_owned_box_can_propose_and_accept_owner_approval() {
    let (mut forge, mut service) = set_up_owner();
    adopt_first(&mut forge, &mut service);
    let proposal = pending_approval(&mut service, 96, 1, 1);
    let reply = accept_approval(&mut service, 97, proposal);
    let people::Reply::Outcome(people::Outcome::ProposalDecided { choice, .. }) = reply else {
        panic!("owner accepts: {reply:?}");
    };
    assert_eq!(choice, people::ProposalChoice::Accepted);
    assert_approval_kept(&mut service);
    let proposal = pending_approval(&mut service, 98, 2, 2);
    let reply = accept_approval(&mut service, 99, proposal);
    let people::Reply::Outcome(people::Outcome::Refused(people::Refused {
        at: None,
        why: people::Why::Refusal(people::Refusal::Judged { why, .. }),
    })) = reply
    else {
        panic!("two people refused: {reply:?}");
    };
    assert!(contains(&why, b"requires 2 distinct known forge people; currently 1 eligible"));
    assert_approval_kept(&mut service);
}
