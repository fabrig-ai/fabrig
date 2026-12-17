use super::*;
use crate::tests::fixtures;
use skein_forge_setup::github::manifest::Target;
use skein_lib::{List, Rng};
use temper_engine_domain_forge as domain;
use temper_protocol_records as records;
use temper_protocol_records_forge as forge_records;

fn service(states: u32, life: Duration) -> crate::Service {
    let mut service = routing_service(states, life);
    fixtures::restart(&mut service);
    crate::engine::clock(service.engine.as_mut().expect("engine"), Time::ZERO, Wall::EPOCH);
    service
}
#[test]
fn record_store_keeps_the_rows_of_a_services_completed_first_start() {
    let ready = fixtures::ready().engine.expect("engine");
    let mut expected = fixtures::records_store_from(ready.store.host.component.into_stores());
    let mut found = fixtures::records_store();
    for range in [
        root::Range::Core(root::CoreRange::Deployment),
        root::Range::Core(root::CoreRange::Settings),
        root::Range::Core(root::CoreRange::People),
        root::Range::Core(root::CoreRange::Tasks),
        root::Range::Forge,
    ] {
        assert_eq!(
            fixtures::load(&mut found, range.clone()),
            fixtures::load(&mut expected, range.clone()),
            "{range:?}"
        );
    }
}
// The page owners emit their measured sizes only in the usual figure write mode.
#[expect(clippy::disallowed_macros, reason = "figure write mode names and writes the sizes")]
pub(super) fn measure_page(name: &str, bytes: usize) {
    if temper_test_env::rewrite() {
        let directory = skein_scratch::paths::tree().join("target/q-pages");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(format!("{name}.txt")), format!("{bytes}\n")).unwrap();
    }
}
// Token routing observes queued root inputs, so it needs no second service's restarted root.
pub(super) fn routing_service(states: u32, life: Duration) -> crate::Service {
    routing_service_at(states, life, None)
}
fn routing_service_at(
    states: u32,
    life: Duration,
    public: Option<crate::startup::application::Origin>,
) -> crate::Service {
    routing_service_with_store(states, life, public, None)
}
fn routing_service_with_store(
    states: u32,
    life: Duration,
    public: Option<crate::startup::application::Origin>,
    store: Option<crate::store::Store>,
) -> crate::Service {
    let config = github_config(states, life, public);
    let mut runtime = List::with_capacity(1);
    runtime
        .push(crate::ForgeRuntime {
            log_family: None,
            log_origins: List::with_capacity(0),
            number: 1,
            address: ([127, 0, 0, 1], 3000).into(),
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
        })
        .unwrap();
    let mut service =
        fixtures::configured_service_with_store(config, &fixtures::seeds(), None, runtime, store).unwrap();
    load_routing(&mut service);
    service
}
fn github_config(
    states: u32,
    life: Duration,
    public: Option<crate::startup::application::Origin>,
) -> fixtures::ConfiguredEngine {
    let mut config = fixtures::configured_engine();
    config.clients.public = public;
    config.forges[0].kind = crate::settings::Kind::GitHub;
    config.identities[0].token = Secret::new(Box::new([]));
    config.identities[0].login = Box::new([]);
    config.identities[0].author.name = Box::new([]);
    config.identities[0].author.email = Box::new([]);
    config.forges[0].api = jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 3000).into()));
    config.forges[0].web = Some(Box::from(b"http://127.0.0.1:3000".as_slice()));
    config.without_records = Box::new([1]);
    config.forges[0].transport = crate::settings::Transport::Plaintext;
    config.limits.setup.states = states;
    config.limits.setup.state_life = life;
    fixtures::fill_files(&mut config);
    config
}
pub(super) fn load_records(engine: &mut crate::engine::Engine) {
    for _ in 0_u32..8 {
        crate::forge::records::advance(engine);
        if engine.forge_records.done() {
            return;
        }
    }
    panic!("forge records did not finish loading");
}
fn load_routing(service: &mut crate::Service) {
    fixtures::mark_store(&mut service.engine.as_mut().expect("engine").store);
    assert!(service.engine.as_ref().expect("engine").setup.component.is_none(), "no host before the rows load");
    load_records(service.engine.as_mut().expect("engine"));
    advance(service.engine.as_mut().expect("engine"));
    assert!(service.engine.as_ref().expect("engine").setup.component.is_some());
    assert!(service.engine.as_ref().expect("engine").forge_records.done());
    for _ in 0..service.engine.as_mut().expect("engine").notes.len() {
        let _startup_note = service.engine.as_mut().expect("engine").notes.pop();
    }
    // These routing tests fake the listeners, leaving the host and forge as their real components.
    for _ in 0..service.engine.as_mut().expect("engine").workers.host.io.len() {
        let skein_io::Request::Listen { owner, addr } =
            service.engine.as_mut().expect("engine").workers.host.io.pop().unwrap()
        else {
            panic!("worker listener")
        };
        let engine = service.engine.as_mut().expect("engine");
        assert!(engine.workers.up(
            Time::ZERO,
            skein_io::Event::Listening { owner, listener: Token::new(78), addr },
            &mut engine.events
        ));
    }
}

pub(super) fn start(service: &mut crate::Service, run: u64, plan: host::Plan) {
    let run = Token::new(run);
    service.engine.as_mut().expect("engine").setup.staged.insert(run, plan).unwrap();
    crate::route::request(service.engine.as_mut().expect("engine"), root::Request::Setup { run });
}
pub(super) fn terminal(service: &mut crate::Service) -> root::SetupEnd {
    for _ in 0_u32..4 {
        advance(service.engine.as_mut().expect("engine"));
        for _ in 0..service.engine.as_mut().expect("engine").events.len() {
            if let Some(root::Event::Setup { end, .. }) = service.engine.as_mut().expect("engine").events.pop() {
                return end;
            }
        }
    }
    panic!("setup terminal")
}
fn manifest(service: &mut crate::Service, run: u64) -> Box<[u8]> {
    start(service, run, host::Plan::Manifest { forge: 1, target: Target::Personal });
    let root::SetupEnd::Done { outcome: root::SetupOutcome::Manifest { state }, .. } = terminal(service) else {
        panic!("manifest")
    };
    state
}
fn row(service: &mut crate::Service, item: Item, bytes: &[u8]) {
    service.engine.as_mut().expect("engine").forge_records.rows.push(
        records::number(1, item),
        Secret::new(match records::encode(item, bytes) {
            Ok(value) => value.into_boxed_slice(),
            Err(records::Unreadable) => Box::from([0]),
        }),
        4096,
    );
}
#[test]
fn the_host_starts_after_loading_with_temper_urls_and_the_configured_limits() {
    let mut service = service(8, Duration::from_secs(3600));
    let state = manifest(&mut service, 1);
    let page = service.setup_page(1, &state, Time::ZERO).unwrap();
    let prefix = b"&quot;name&quot;:&quot;temper-";
    let at = skein_lib::bytes::find(page, prefix).expect("proposed App name starts with temper-");
    let tail = page.get(at..).unwrap().strip_prefix(prefix).unwrap();
    let (suffix, rest) = tail.split_at_checked(6).expect("six suffix digits");
    for byte in suffix {
        assert!(byte.is_ascii_digit() || (b'a'..=b'f').contains(byte));
    }
    assert!(rest.starts_with(b"&quot;"));
    for expected in
        [b"/forges/1/github/redirect".as_slice(), b"/forges/1/github/setup", b"http://127.0.0.1:3000/settings/apps/new"]
    {
        assert!(contains(page, expected));
    }
    assert_eq!(service.engine.as_ref().expect("engine").setup.env.limits.runs, 8);
    assert_eq!(service.engine.as_ref().expect("engine").setup.env.limits.states, 8);
    assert!(service.engine.as_ref().expect("engine").setup.io.is_empty(), "manifest is local");
}
#[test]
fn reads_use_the_retained_row_past_its_version_and_absence_answers_none() {
    for present in [false, true] {
        let mut service = service(8, Duration::from_secs(3600));
        if present {
            row(&mut service, Item::AppSlug, b"app-fixture");
        }
        start(&mut service, 1, host::Plan::Install { forge: 1 });
        let end = terminal(&mut service);
        let (_, host::Answer::Read(value)) = service.engine.as_mut().expect("engine").setup.answers.pop().unwrap()
        else {
            panic!("read answer")
        };
        assert_eq!(
            match &value {
                Some(value) => Some(value.expose().len()),
                None => None,
            },
            if present { Some(11) } else { None }
        );
        match end {
            root::SetupEnd::Done { outcome: root::SetupOutcome::Install { url, .. }, .. } => {
                assert!(url.starts_with(b"http://127.0.0.1:3000/apps/app-fixture/"));
            }
            root::SetupEnd::Stopped { reason, .. } => assert!(reason.ends_with(b"Missing")),
            root::SetupEnd::Done { .. } => panic!("install terminal"),
        }
        assert!(service.engine.as_ref().expect("engine").setup.io.is_empty());
    }
}
#[test]
fn pages_expire_on_their_done_clock_and_reload_does_not_consume_them() {
    let mut service = service(2, Duration::from_secs(3));
    let state = manifest(&mut service, 1);
    for seconds in [0, 2, 2] {
        assert!(service.setup_page(1, &state, Time::ZERO.saturating_add(Duration::from_secs(seconds))).is_some());
    }
    assert!(service.setup_page(2, &state, Time::ZERO).is_none());
    assert!(service.setup_page(1, &state, Time::ZERO.saturating_add(Duration::from_secs(3))).is_none());
    service.engine.as_mut().expect("engine").env.now = Time::ZERO.saturating_add(Duration::from_secs(3));
    advance(service.engine.as_mut().expect("engine"));
    assert!(service.engine.as_ref().expect("engine").setup.pages.is_empty());
    assert_eq!(service.engine.as_ref().expect("engine").setup.next_deadline(), None);
}
#[test]
fn the_oldest_page_is_dropped_at_capacity() {
    let mut service = service(1, Duration::from_secs(3600));
    let first = manifest(&mut service, 1);
    let second = manifest(&mut service, 2);
    assert!(service.setup_page(1, &first, Time::ZERO).is_none());
    assert!(service.setup_page(1, &second, Time::ZERO).is_some());
}
#[test]
fn an_install_can_evict_a_manifests_state_while_its_page_lives() {
    let mut service = service(1, Duration::from_secs(3600));
    let state = manifest(&mut service, 1);
    row(&mut service, Item::AppSlug, b"app-fixture");
    start(&mut service, 2, host::Plan::Install { forge: 1 });
    assert!(let_done(terminal(&mut service)));
    assert!(service.setup_page(1, &state, Time::ZERO).is_some());
    // The slug above only made an Install-purpose state; no App remains in this host-state fixture.
    service.engine.as_mut().expect("engine").forge_records.rows =
        crate::forge::records::Loader::new(&fixtures::configured_engine().limits).rows;
    start(&mut service, 3, host::Plan::Convert { forge: 1, code: code(), state });
    let root::SetupEnd::Stopped { forge, reason } = terminal(&mut service) else { panic!("evicted state refused") };
    assert_eq!(forge, 1);
    assert!(reason.ends_with(b"Unknown"));
    assert!(service.engine.as_ref().expect("engine").setup.io.is_empty(), "evicted state sends no conversion");
}
fn let_done(end: root::SetupEnd) -> bool {
    match end {
        root::SetupEnd::Done { .. } => true,
        root::SetupEnd::Stopped { .. } => false,
    }
}
fn code() -> Secret {
    Secret::new(Box::from(skein_lib::Decimal::of(Rng::new(805).next_u64()).as_bytes()))
}

pub(super) struct Face {
    owner: Option<Token>,
    hold_done: bool,
    done: Option<host::Event>,
    pub(super) wire: skein_world::stream::Wire,
}
impl Face {
    pub(super) fn new() -> Self {
        Self { owner: None, hold_done: false, done: None, wire: skein_world::stream::Wire::new(7) }
    }
    pub(super) fn turn(&mut self, service: &mut crate::Service) {
        for _ in 0_u32..service.engine.as_mut().expect("engine").setup.io.len() {
            match service.engine.as_mut().expect("engine").setup.io.pop().unwrap() {
                skein_io::Request::Connect { owner, .. } => {
                    self.owner = Some(owner);
                    self.wire = skein_world::stream::Wire::new(7);
                    service
                        .engine
                        .as_mut()
                        .expect("engine")
                        .setup
                        .up(skein_io::Event::Connecting { owner, socket: Token::new(123) });
                    service.engine.as_mut().expect("engine").setup.up(skein_io::Event::Connected { owner });
                }
                skein_io::Request::Stream { down, .. } => self.wire.take(down),
                skein_io::Request::Close { .. }
                | skein_io::Request::CloseAfterFlush { .. }
                | skein_io::Request::Abort { .. } => {
                    service
                        .engine
                        .as_mut()
                        .expect("engine")
                        .setup
                        .up(skein_io::Event::Closed { owner: self.owner.take().unwrap() });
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
                | skein_io::Request::Window { .. } => panic!("setup socket request"),
            }
        }
        if let Some(owner) = self.owner
            && let Some(up) = self.wire.answer()
        {
            service.engine.as_mut().expect("engine").setup.up(skein_io::Event::Stream { owner, up });
        }
        if self.hold_done {
            let engine = service.engine.as_mut().unwrap();
            for _ in 0..engine.setup.above.len() {
                let event = engine.setup.above.pop().unwrap();
                match event {
                    done @ host::Event::Done { .. } => self.done = Some(done),
                    other @ (host::Event::Need { .. }
                    | host::Event::Stop { .. }
                    | host::Event::Said { .. }
                    | host::Event::Closed) => {
                        engine.setup.above.push(other);
                    }
                }
            }
        }
        advance(service.engine.as_mut().expect("engine"));
    }
    pub(super) fn settle(&mut self, service: &mut crate::Service) {
        // The picker's full page needs more turns than the small scripted replies.
        for _ in 0_u32..4096 {
            self.turn(service);
            let engine = service.engine.as_ref().expect("engine");
            if !engine.setup.work_pending(engine.env.now)
                && !engine.setup.lifecycle_ready(engine)
                && (self.owner.is_none() || !self.wire.work_pending())
            {
                return;
            }
        }
        let engine = service.engine.as_ref().expect("engine");
        panic!(
            "setup face did not settle: io {}, above {}, lifecycle {}, wire {}, deadline {:?}, now {:?}",
            engine.setup.io.len(),
            engine.setup.above.len(),
            engine.setup.lifecycle_ready(engine),
            self.owner.is_some() && self.wire.work_pending(),
            engine.setup.next_deadline(),
            engine.env.now,
        );
    }
    fn reply(&mut self, service: &mut crate::Service, body: &[u8]) {
        self.reply_status(service, b"200 OK", body);
    }
    fn reply_status(&mut self, service: &mut crate::Service, status: &[u8], body: &[u8]) {
        let length = skein_lib::Decimal::of(skein_lib::len_u64(body.len()));
        let head = b"HTTP/1.1 ";
        let content = b"\r\nContent-Length: ";
        let mut writer = skein_lib::Writer::new(
            head.len()
                .checked_add(status.len())
                .unwrap()
                .checked_add(content.len())
                .unwrap()
                .checked_add(length.as_bytes().len())
                .unwrap()
                .checked_add(4)
                .unwrap()
                .checked_add(body.len())
                .unwrap(),
        );
        writer.put(head).unwrap();
        writer.put(status).unwrap();
        writer.put(content).unwrap();
        writer.put(length.as_bytes()).unwrap();
        writer.put(b"\r\n\r\n").unwrap();
        writer.put(body).unwrap();
        self.wire.write(&writer.finish());
        self.settle(service);
    }
    pub(super) fn sent(&mut self, service: &mut crate::Service) {
        self.settle(service);
        let engine = service.engine.as_ref().expect("engine");
        assert!(
            contains(&self.wire.received, b"\r\n\r\n"),
            "request sent: runs {:?}, events {:?}, notes {:?}, answers {:?}, bytes {}",
            engine.setup.runs,
            engine.events,
            engine.notes,
            engine.setup.answers,
            self.wire.received.len()
        );
    }
}
#[test]
fn the_face_settles_delayed_io_and_due_pages_without_waiting_for_future_deadlines() {
    let mut service = service(8, Duration::from_secs(3));
    let state = manifest(&mut service, 1);
    start(&mut service, 2, host::Plan::Convert { forge: 1, code: code(), state });
    let mut face = Face::new();
    face.sent(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.setup.io.is_empty());
    assert!(engine.setup.above.is_empty());
    assert!(!face.wire.work_pending());
    assert!(!engine.setup.pages.is_empty(), "future deadlines do not keep the face running");

    service.engine.as_mut().unwrap().env.now = Time::ZERO.saturating_add(Duration::from_secs(3));
    face.settle(&mut service);
    assert!(service.engine.as_ref().unwrap().setup.pages.is_empty(), "due pages are expired");
    face.reply_status(&mut service, b"403 Forbidden", b"");
    assert!(face.owner.is_none(), "the refused request closes before settling");
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.setup.io.is_empty());
    assert!(engine.setup.above.is_empty());
    assert!(!engine.setup.work_pending(engine.env.now));
    let root::SetupEnd::Stopped { reason, .. } = terminal(&mut service) else { panic!("conversion refused") };
    assert!(contains(&reason, b"Refused(403)"));
}
fn writing() -> (crate::Service, Face) {
    writing_account(USER_APP)
}
fn writing_account(app: &[u8]) -> (crate::Service, Face) {
    let mut service = service(8, Duration::from_secs(3600));
    let state = manifest(&mut service, 1);
    start(&mut service, 2, host::Plan::Convert { forge: 1, code: code(), state });
    let face = conversion_account(&mut service, app);
    (service, face)
}
const USER_APP: &[u8] = br#"{"id":7,"slug":"app-fixture","owner":{"id":122,"login":"owner-fixture","type":"User"}}"#;
fn conversion_replies(service: &mut crate::Service) -> Face {
    conversion_account(service, USER_APP)
}
fn conversion_account(service: &mut crate::Service, app: &[u8]) -> Face {
    let mut face = Face::new();
    face.sent(service);
    let der = skein_fake_forge_github::keys::KEYS[0];
    let encoded =
        skein_lib::base64::encoded_len(skein_lib::base64::Alphabet::Standard, u32::try_from(der.len()).unwrap())
            .unwrap();
    let mut base64 = skein_lib::Writer::new(usize::try_from(encoded).unwrap());
    skein_lib::base64::encode(skein_lib::base64::Alphabet::Standard, der, &mut base64).unwrap();
    let prefix = br#"{"id":7,"slug":"app-fixture","owner":{"id":1,"login":"owner-fixture"},"pem":"-----BEGIN RSA PRIVATE KEY-----\n"#;
    let suffix = br#"\n-----END RSA PRIVATE KEY-----\n","client_id":"fixture","client_secret":"unused","webhook_secret":"unused"}"#;
    let mut body = skein_lib::Writer::new(
        prefix.len().checked_add(usize::try_from(encoded).unwrap()).unwrap().checked_add(suffix.len()).unwrap(),
    );
    body.put(prefix).unwrap();
    body.put(&base64.finish()).unwrap();
    body.put(suffix).unwrap();
    face.reply(service, &body.finish());
    face.sent(service);
    face.reply(service, app);
    face.sent(service);
    face.reply(service, br#"{"id":9,"login":"app-fixture[bot]"}"#);
    if service.engine.as_mut().expect("engine").setup.writes.is_empty() {
        if let Some(root::Event::Setup { end, .. }) = service.engine.as_mut().expect("engine").events.pop() {
            panic!("conversion terminal: {end:?}");
        }
        panic!(
            "conversion pending: owner {}, incoming {}, outgoing {}",
            face.owner.is_some(),
            service.engine.as_mut().expect("engine").setup.above.len(),
            service.engine.as_mut().expect("engine").setup.io.len()
        );
    }
    face
}
#[test]
fn written_is_answered_only_after_kept_and_the_routing_rows_follow_each_keep() {
    let (mut service, mut face) = writing();
    for expected in [Item::AppMade, Item::AppId, Item::AppSlug, Item::AppKey, Item::User] {
        assert!(service.engine.as_ref().expect("engine").setup.answers.is_empty(), "Written must wait for Kept");
        assert!(
            (match service.engine.as_ref().expect("engine").forge_records.rows.forge(1) {
                Some(rows) => rows.get(expected).ok(),
                None => None,
            })
            .is_none(),
            "unkept row is invisible"
        );
        let owner = *service.engine.as_mut().expect("engine").setup.writes.first().unwrap().0;
        let write = service.engine.as_mut().expect("engine").setup.writes.get(&owner).unwrap();
        assert_eq!(write.number, records::number(1, expected));
        assert_eq!(write.value.expose().get(..2), Some(records::VERSION.to_be_bytes().as_slice()));
        answer(service.engine.as_mut().expect("engine"), StoreEvent::Kept { owner });
        assert_eq!(
            service.engine.as_mut().expect("engine").setup.answers.pop(),
            Some((Token::new(2), host::Answer::Written))
        );
        service.engine.as_mut().expect("engine").forge_records.rows.forge(1).unwrap().get(expected).unwrap();
        face.turn(&mut service);
    }
    advance(service.engine.as_mut().expect("engine"));
    let owner = *service.engine.as_mut().expect("engine").setup.writes.first().unwrap().0;
    assert_eq!(
        service.engine.as_ref().expect("engine").setup.writes.get(&owner).unwrap().number,
        records::number(1, Item::Origin)
    );
    answer(service.engine.as_mut().expect("engine"), StoreEvent::Kept { owner });
    assert!(let_done(terminal(&mut service)));
}
#[test]
fn a_failed_keep_stops_the_engine_and_never_answers_written() {
    let (mut service, _face) = writing();
    let owner = *service.engine.as_mut().expect("engine").setup.writes.first().unwrap().0;
    let Some(StoreEvent::Kept { owner: kept }) = service.engine.as_mut().expect("engine").store.host.above.pop() else {
        panic!("pending keep terminal")
    };
    assert_eq!(kept, owner);
    service.engine.as_mut().expect("engine").store.host.above.push(StoreEvent::Corrupt { owner });
    crate::engine::iterate(service.engine.as_mut().expect("engine"), Time::ZERO, Wall::EPOCH);
    assert!(service.end().is_some());
    assert!(service.engine.as_ref().expect("engine").setup.answers.is_empty());
}
#[test]
fn draining_closes_the_host_and_waits_for_closed() {
    let mut service = service(8, Duration::from_secs(3600));
    let state = manifest(&mut service, 1);
    start(&mut service, 2, host::Plan::Convert { forge: 1, code: code(), state });
    let mut face = Face::new();
    face.sent(&mut service);
    crate::stop::shutdown(service.engine.as_mut().expect("engine"));
    crate::stop::drained(service.engine.as_mut().expect("engine"));
    advance(service.engine.as_mut().expect("engine"));
    assert!(!service.engine.as_ref().expect("engine").setup.closed, "Closed waits for the live socket");
    face.turn(&mut service);
    assert!(service.engine.as_ref().expect("engine").setup.closed);
    assert!(service.engine.as_ref().expect("engine").setup.pages.is_empty());
    assert_eq!(service.engine.as_ref().expect("engine").setup.next_deadline(), None);
}
fn tls_forges() -> (fixtures::ConfiguredEngine, List<crate::ForgeRuntime>) {
    // Skein's fixed TLS-world root, carried here without another test dependency.
    let root = skein_lib::base64::decode(
        skein_lib::base64::Alphabet::Standard,
        concat!(
            "MIIBmDCCAT+gAwIBAgIUHvatnWfGKnu6ssb8pgtoqmWxTcQwCgYIKoZIzj0EAwIwGjEYMBYGA1UEAwwPc2tlaW4gdGVzdCByb290",
            "MB4XDTI2MDEwMTAwMDAwMFoXDTM2MDEwMTAwMDAwMFowGjEYMBYGA1UEAwwPc2tlaW4gdGVzdCByb290MFkwEwYHKoZIzj0CAQYI",
            "KoZIzj0DAQcDQgAElnuG+BWgtzb++8N0S1weL+2KuE3Fb9nx992dyCDQ6GJdAwludLQPNm9HNipn55h9kfFjKtdy/de0tsxuavfE",
            "UqNjMGEwHQYDVR0OBBYEFPmq8/JFoN7ZJ8taLdr3/hphqvWjMB8GA1UdIwQYMBaAFPmq8/JFoN7ZJ8taLdr3/hphqvWjMA8GA1Ud",
            "EwEB/wQFMAMBAf8wDgYDVR0PAQH/BAQDAgEGMAoGCCqGSM49BAMCA0cAMEQCIEtpmEfeTnDuXGC/OGm3Q7fM97DmGIwA3AUsfwTn",
            "AaLNAiAdXjbm1OYLV5vW4t68UIk4Kzxdk5qEue0bPNUZ9oISMw==",
        )
        .as_bytes(),
        412,
    )
    .unwrap();
    let mut config = fixtures::configured_engine();
    config.forges =
        Box::new([fixtures::forges().into_iter().next().unwrap(), fixtures::forges().into_iter().next().unwrap()]);
    config.without_records = Box::new([1, 2]);
    let mut runtime = List::with_capacity(2);
    for (index, (number, name, address)) in
        [(1, "first.test", [192, 0, 2, 7]), (2, "second.test", [192, 0, 2, 8])].into_iter().enumerate()
    {
        config.forges[index].number = number;
        config.forges[index].kind = crate::settings::Kind::GitHub;
        config.forges[index].transport =
            crate::settings::Transport::Tls { server_name: name.as_bytes().into(), trust: None };
        let (trust, _) = skein_tls::Config::from_der(core::slice::from_ref(&root), &[name.as_bytes()]).unwrap();
        runtime
            .push(crate::ForgeRuntime {
                log_family: None,
                log_origins: List::with_capacity(0),
                number,
                address: (address, 443).into(),
                transport: skein_forge_connection::settings::Transport::Tls {
                    server_name: skein_tls::Name::new(name).unwrap(),
                    trust,
                },
            })
            .unwrap();
    }
    (config, runtime)
}
#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "compare each prepared public trust configuration without exposing credentials"
)]
fn each_github_tls_entry_keeps_its_prepared_name_trust_and_address() {
    let (config, runtime) = tls_forges();
    let mut endpoints = fixtures::configured_endpoints(&config, runtime).unwrap();
    let setup = fixture_setup(&config, &mut endpoints).unwrap();
    assert_eq!(setup.served.len(), 2);
    let (settings, _) = setup.pending.unwrap();
    assert_eq!(settings.forges.len(), 2);
    assert_eq!(settings.user_agent.as_ref(), crate::forge::USER_AGENT.as_bytes());
    for endpoint in &endpoints.forges {
        let mut entry = None;
        for candidate in &settings.forges {
            if candidate.number() == endpoint.number {
                entry = Some(candidate);
                break;
            }
        }
        let entry = entry.unwrap();
        assert_eq!(entry.address, endpoint.address);
        let host::Transport::Tls { server_name, trust } = &entry.transport else { panic!("TLS entry") };
        let skein_forge_connection::settings::Transport::Tls { server_name: name, trust: prepared } =
            &endpoint.transport
        else {
            panic!("prepared TLS")
        };
        assert_eq!(server_name, name);
        assert_eq!(alloc::format!("{trust:?}"), alloc::format!("{prepared:?}"));
    }
}
#[test]
fn admitted_tls_starts_after_rows_and_serves_a_local_manifest() {
    let (config, runtime) = configured(8, 8, true);
    let mut service = fixtures::configured_service(config, &fixtures::seeds(), None, runtime).unwrap();
    assert!(service.engine.as_ref().expect("engine").setup.component.is_none(), "no host before the rows load");
    let (settings, _) = service.engine.as_ref().expect("engine").setup.pending.as_ref().unwrap();
    assert_eq!(settings.forges.len(), 2);
    for entry in &settings.forges {
        let host::Transport::Tls { .. } = &entry.transport else { panic!("admitted TLS") };
        assert!(service.engine.as_ref().expect("engine").setup.served.contains_key(&entry.number()));
    }
    fixtures::replace_store(&mut service, fixtures::records_store());
    load_records(service.engine.as_mut().expect("engine"));
    advance(service.engine.as_mut().expect("engine"));
    assert!(service.engine.as_ref().expect("engine").forge_records.done());
    assert!(service.engine.as_ref().expect("engine").setup.component.is_some());
    for _ in 0..service.engine.as_mut().expect("engine").notes.len() {
        let _startup_note = service.engine.as_mut().expect("engine").notes.pop();
    }
    let state = manifest(&mut service, 1);
    assert!(service.setup_page(1, &state, Time::ZERO).is_some());
    assert!(service.end().is_none());
    assert!(service.engine.as_ref().expect("engine").setup.io.is_empty(), "manifest is local");
}
#[test]
fn the_host_names_the_metadata_limits_and_rejects_bad_start_limits() {
    let mut service = service(8, Duration::from_secs(3600));
    let setup = &mut service.engine.as_mut().expect("engine").setup;
    assert_eq!(setup.env.limits.inner, 32);
    let mut found = jig_protocol_config::Problems::empty();
    settings::problems(host::Unusable::GitHubMetadata { inner: 1, string_bytes: 1 }, &mut found);
    for (index, name) in [b"forge_component.inner".as_slice(), b"forge_component.string_bytes"].into_iter().enumerate()
    {
        assert_eq!(found.problems.get(u32::try_from(index).unwrap()).unwrap().path, settings::limit_path(name));
    }
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    for part in bytes.windows(needle.len()) {
        if part == needle {
            return true;
        }
    }
    false
}
#[test]
fn every_host_unusable_arm_has_an_operator_path() {
    use host::Stacked::{HttpOverTls, TlsOverIo};
    use host::{Stacked, Unusable};
    for why in [
        Unusable::Zero,
        Unusable::Io,
        Unusable::Tls,
        Unusable::TokenBytes { token_bytes: 1 },
        Unusable::Documents(skein_forge::forgejo::limits::Problem::Depth),
        Unusable::GitHubDocuments(skein_forge::github::limits::Problem::Depth),
        Unusable::GitHubMetadata { inner: 1, string_bytes: 1 },
        Unusable::Stack { stacked: Stacked::HttpOverIo, demand: 2, cap: 1 },
        Unusable::Stack { stacked: HttpOverTls, demand: 2, cap: 1 },
        Unusable::Stack { stacked: TlsOverIo, demand: 2, cap: 1 },
        Unusable::Stack { stacked: Stacked::JsonOverHttp, demand: 2, cap: 1 },
        Unusable::Forges { forges: 1 },
        Unusable::Duplicate { forge: 1 },
        Unusable::Address { forge: 1 },
        Unusable::PlaintextName { forge: 1 },
        Unusable::Request { forge: 1 },
        Unusable::Given {
            forge: 1,
            refused: skein_forge_setup::given::Refused {
                place: skein_forge_setup::given::Place::Deadline,
                other: None,
            },
        },
        Unusable::GitHubGiven {
            forge: 1,
            refused: skein_forge_setup::github::given::Refused {
                place: skein_forge_setup::github::given::Place::Backoff,
                other: Some(skein_forge_setup::github::given::Place::BackoffMax),
            },
        },
        Unusable::Reachable { forge: 1, reachable: 2, inner: 1 },
    ] {
        let mut found = jig_protocol_config::Problems::empty();
        settings::problems(why, &mut found);
        assert!(!found.is_empty());
        let Unusable::Stack { stacked, .. } = why else { continue };
        let expected: &[&[u8]] = match stacked {
            HttpOverTls => &[b"forge_component.chunk", b"forge_component.tls.read", b"forge_component.tls.send"],
            TlsOverIo => &[b"forge_component.tls.read", b"forge_component.tls.send", b"io.intake", b"io.output"],
            Stacked::HttpOverIo | Stacked::JsonOverHttp => continue,
        };
        assert_eq!(found.problems.len(), u32::try_from(expected.len()).unwrap());
        for (problem, name) in found.problems.iter().zip(expected) {
            assert_eq!(problem.path, settings::limit_path(name));
        }
    }
}
#[test]
fn invalid_host_limits_stop_after_load_and_setup_overrides_are_checked() {
    let mut service = service(8, Duration::from_secs(3600));
    let mut config = fixtures::configured_engine();
    config.forges[0].kind = crate::settings::Kind::GitHub;
    config.identities[0].token = Secret::new(Box::new([]));
    config.identities[0].login = Box::new([]);
    config.identities[0].author.name = Box::new([]);
    config.identities[0].author.email = Box::new([]);
    config.without_records = Box::new([1]);
    config.limits.forge_component.inner = 13;
    config.limits.picker.page = 1;
    let mut endpoints =
        fixtures::configured_endpoints(&fixtures::configured_engine(), fixtures::forge_runtime()).unwrap();
    service.engine.as_mut().expect("engine").setup = fixture_setup(&config, &mut endpoints).unwrap();
    advance(service.engine.as_mut().expect("engine"));
    assert!(service.end().is_some());
    let mut own = temper_limits_fixtures::small();
    for name in [b"setup.states".as_slice(), b"setup.runs", b"setup.state_life_ms"] {
        assert_eq!(crate::limits::apply(&mut own, name, 0), Err(crate::limits::Refused::Range));
    }
    assert_eq!(crate::limits::apply(&mut own, b"setup.runs", 3), Ok(()));
    assert_eq!(own.setup.runs, 3);
}

#[test]
fn stopped_connection_text_has_a_fixed_bound() {
    use skein_forge_connection::{StartRead, Stopped, Value};
    let mut reasons = List::with_capacity(13);
    for value in [Value::Credential, Value::Token, Value::Key, Value::User, Value::Secret] {
        reasons.push(Stopped::Invalid { value }).unwrap();
    }
    for read in [StartRead::User, StartRead::ApiSettings, StartRead::Installations, StartRead::Mint, StartRead::Viewer]
    {
        reasons.push(Stopped::Refused { read, status: u16::MAX }).unwrap();
    }
    reasons.push(Stopped::TokenRefused { installation: u64::MAX, status: u16::MAX }).unwrap();
    reasons.push(Stopped::OtherUser { user: u64::MAX }).unwrap();
    reasons.push(Stopped::KeyRefused).unwrap();
    for why in &reasons {
        assert!(
            skein_lib::len_u64(lifecycle::stopped_text(*why).len()) <= temper_engine_domain_forge::STOPPED_TEXT_BYTES
        );
    }
}
fn configured(runs: u32, states: u32, tls: bool) -> (fixtures::ConfiguredEngine, List<crate::ForgeRuntime>) {
    let (mut config, runtime) =
        if tls { tls_forges() } else { (fixtures::configured_engine(), fixtures::forge_runtime()) };
    config.forges[0].kind = crate::settings::Kind::GitHub;
    config.identities[0].token = Secret::new(Box::new([]));
    config.identities[0].login = Box::new([]);
    config.identities[0].author.name = Box::new([]);
    config.identities[0].author.email = Box::new([]);
    config.without_records = Box::new([1]);
    config.limits.setup.runs = runs;
    config.limits.setup.states = states;
    fixtures::fill_files(&mut config);
    (config, runtime)
}

#[path = "setup_reachable.rs"]
mod reachable_tests;

#[path = "setup_lifecycle.rs"]
pub(crate) mod lifecycle_tests;

#[path = "setup_adoption.rs"]
mod adoption_tests;

#[test]
fn an_unresolved_forge_keeps_its_setup_entry_but_restored_and_asked_connects_never_dial() {
    let mut config = fixtures::configured_engine();
    config.forges[0].kind = crate::settings::Kind::GitHub;
    config.forges[0].api = jig_protocol_config::Address::Host { name: b"forge.example".as_slice().into(), port: 443 };
    config.without_records = Box::new([1]);
    let mut other = fixtures::forges().into_iter().next().unwrap();
    other.number = 2;
    let first = config.forges.into_iter().next().unwrap();
    config.forges = Box::new([first, other]);
    fixtures::fill_files(&mut config);
    let mut runtime = fixtures::forge_runtime();
    runtime.get_mut(0).unwrap().address = crate::forge::HELD_ADDRESS;
    let mut endpoints = List::with_capacity(2);
    endpoints.push(runtime.into_boxed().into_iter().next().unwrap()).unwrap();
    let mut other = fixtures::forge_runtime().into_boxed().into_iter().next().unwrap();
    other.number = 2;
    endpoints.push(other).unwrap();
    let mut service = fixtures::configured_service(config, &fixtures::seeds(), None, endpoints).unwrap();
    let setup = &service.engine.as_ref().unwrap().setup;
    assert!(setup.served.contains_key(&1), "the held forge still has a setup entry");
    let (settings, _) = setup.pending.as_ref().unwrap();
    assert_eq!(settings.forges.len(), 2, "both the held GitHub and connected Forgejo serve picker reads");
    assert_eq!(settings.forges.get(0).unwrap().address, skein_io::Addr::Ip(crate::forge::HELD_ADDRESS));
    lifecycle_tests::app(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let expected = forge_records::origin(
        skein_forge_connection::settings::Kind::GitHub,
        &engine.workers.forges.get(1).expect("fixture forge").api,
    );
    assert!(
        forge_records::access(
            skein_forge_connection::settings::Kind::GitHub,
            &expected,
            engine.forge_records.rows.forge(1).unwrap(),
            &engine.forge_records.bounds,
            false
        )
        .is_ok(),
        "restorable access"
    );
    engine.store = fixtures::records_store();
    engine.forge_records.loaded(Box::new([]), None);
    load_records(engine);
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::ForgeNotConnected {
            number: 1,
            why: crate::NotConnected::Unreachable { host: b"forge.example".as_slice().into() }
        })
    );
    for (number, _) in &engine.forge.starts {
        assert_ne!(*number, 1);
    }
    engine.forge.iterate(Time::ZERO, Wall::EPOCH);
    let mut other_connects = 0_u32;
    for request in &engine.forge.io {
        if let skein_io::Request::Connect { addr, .. } = request {
            assert_eq!(*addr, skein_io::Addr::Ip(([127, 0, 0, 1], 3000).into()));
            other_connects += 1;
        }
    }
    assert_eq!(other_connects, 1, "the resolved forge connects normally");
    advance(engine);
    for (run, plan) in
        [(1, host::Plan::Manifest { forge: 1, target: Target::Personal }), (2, host::Plan::Install { forge: 1 })]
    {
        start(&mut service, run, plan);
        let root::SetupEnd::Stopped { forge, reason } = terminal(&mut service) else { panic!("held setup refused") };
        assert_eq!(forge, 1);
        assert_eq!(reason.as_ref(), b"unreachable: forge.example");
    }
    let engine = service.engine.as_ref().unwrap();
    for (number, _) in &engine.forge.starts {
        assert_ne!(*number, 1);
    }
    assert!(engine.setup.io.is_empty(), "no held setup request reaches a socket");
    assert!(engine.setup.runs.is_empty(), "the host never receives a held plan");
    assert_eq!(engine.domain.forge_connection(1), temper_engine_domain_forge::Connection::NotConnected);
}

#[path = "git_tokens.rs"]
mod git_tokens;

fn local_config(records: bool, fake: bool) -> fixtures::ConfiguredEngine {
    let mut config = fixtures::configured_engine();
    config.forges[0].api = jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 9).into()));
    config.setup = Box::new([fixtures::owned_setup(1)]);
    config.setup[0].entry.asked = false;
    if fake {
        config.setup[0].entry.mode = temper_forge_setup::setup::Mode::Fake(temper_forge_setup::setup::Fake {
            listen: ([127, 0, 0, 1], 9).into(),
            git: b"/data/git".as_slice().into(),
            owner: b"demo".as_slice().into(),
            repositories: Box::new([]),
        });
    }
    if records {
        config.without_records = Box::new([1]);
        config.forges[0].user = 0;
        config.identities[0].token = Secret::new(Box::new([]));
        config.identities[0].login = if fake { Box::new([]) } else { b"git-user".as_slice().into() };
    }
    config.limits.forge.client.repositories = 3;
    config.limits.forge.output = 96;
    fixtures::fill_files(&mut config);
    config
}
fn kept_record(store: &mut crate::store::Store, forge: u16, item: Item, bytes: &[u8]) {
    let owner = Token::new(901);
    assert!(
        store
            .secrets(
                owner,
                fixtures::application_request(
                    records::number(forge, item),
                    Secret::new(match records::encode(item, bytes) {
                        Ok(value) => value.into_boxed_slice(),
                        Err(records::Unreadable) => Box::from([0]),
                    })
                )
            )
            .is_none()
    );
    let answer = store.host.above.pop();
    let Some(StoreEvent::Kept { owner: found }) = answer else {
        panic!("durable seed: {answer:?}, marked: {}", store.host.mark_durable());
    };
    assert_eq!(found, owner);
}
fn local_store(token: bool) -> crate::store::Store {
    use temper_engine_domain_forge::Stored;
    let mut store = fixtures::records_store();
    store.host.ask(jig_protocol_store::Request::Get {
        owner: Token::new(994),
        key: jig_protocol_store::Get::Jig(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)),
    });
    let Some(StoreEvent::Got {
        row:
            Some(jig_protocol_store::Row::Jig(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
                mut header,
            )))),
        ..
    }) = store.host.above.pop()
    else {
        panic!("completed deployment")
    };
    header.commits = header.commits.checked_add(1).unwrap();
    if token {
        kept_record(&mut store, 1, Item::AdminToken, b"test-admin");
    }
    for (item, value) in
        [(Item::ApiToken, b"test-api".as_slice()), (Item::GitToken, b"test-git"), (Item::User, &42_u64.to_le_bytes())]
    {
        kept_record(&mut store, 1, item, value);
    }
    let row = local_repository();
    store
        .down(root::StoreRequest::Commit {
            number: header.commits,
            writes: Box::new([
                root::Write::Save(root::Record::Core(jig_domain_core::Record::Core(
                    jig_domain_core::CoreRecord::Deployment(header),
                ))),
                root::Write::Save(root::Record::Forge { row: Box::new(Stored::Repository(row)) }),
                root::Write::Save(root::Record::Forge { row: Box::new(Stored::Forge(fixtures::forge_record(1))) }),
            ]),
        })
        .expect("fixture store request admitted");
    let Some(StoreEvent::Committed { number, .. }) = store.host.above.pop() else {
        panic!("durable repository");
    };
    assert_eq!(number, header.commits);
    store
}
fn local_repository() -> domain::Repository {
    use temper_engine_domain_forge::{Kinds, Protection, Repository, Role};
    Repository {
        contexts: Box::new([]),
        landing: b"main".as_slice().into(),
        refusals: Box::default(),
        workflows: Box::default(),
        project: 1,
        home: true,
        provider: skein_forge::api::Repository { forge: 1, repository: 41 },
        host: b"forge.example".as_slice().into(),
        owner: b"demo".as_slice().into(),
        name: b"widget".as_slice().into(),
        prefix: b"temper/".as_slice().into(),
        role: Role::Owned,
        ci: true,
        checks: Box::new([]),
        kinds: Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: Protection::Absent,
        settings: skein_forge::api::Settings {
            default_branch: b"main".as_slice().into(),
            merge: true,
            squash: true,
            rebase: false,
        },
    }
}
/// The test's side of the setup plans: each run the layer starts is taken here, given its plan's reads,
/// writes and end as `skein-forge-setup` holds them, and the layer's answers are returned.
pub(super) struct Plays;
impl Plays {
    /// Holds the layer's requests of the plans from here on.
    pub(super) fn script(service: &mut crate::Service) {
        service.engine.as_mut().unwrap().setup.script = Some(Queue::uncapped());
    }
    fn pass(service: &mut crate::Service) {
        let engine = service.engine.as_mut().unwrap();
        crate::engine::answer(engine);
        advance(engine);
    }
    /// The next run the layer starts, and its plan.
    pub(super) fn next(service: &mut crate::Service) -> (Token, host::Plan) {
        for _ in 0_u32..512 {
            let script = service.engine.as_mut().unwrap().setup.script.as_mut().expect("scripted plans");
            while let Some(request) = script.pop() {
                if let host::Request::Run { run, plan } = request {
                    return (run, plan);
                }
            }
            Self::pass(service);
        }
        panic!("the layer starts a plan");
    }
    /// Gives the run one need of its plan and settles until the layer answers it.
    pub(super) fn need(service: &mut crate::Service, run: Token, need: host::Need) -> host::Answer {
        service.engine.as_mut().unwrap().setup.above.push(host::Event::Need { run, need });
        for _ in 0_u32..512 {
            Self::pass(service);
            let script = service.engine.as_mut().unwrap().setup.script.as_mut().expect("scripted plans");
            while let Some(request) = script.pop() {
                if let host::Request::Answer { run: answered, answer } = request {
                    assert_eq!(answered, run, "the answer is the run's");
                    return answer;
                }
            }
        }
        panic!("the layer answers the need");
    }
    /// The run's plan writes an item; the layer answers Written once it is kept.
    pub(super) fn write(service: &mut crate::Service, run: Token, item: skein_forge_setup::item::Item, bytes: &[u8]) {
        let need = host::Need::Write { item, bytes: Secret::new(bytes.into()) };
        assert_eq!(Self::need(service, run, need), host::Answer::Written, "{item:?} kept");
    }
    /// The run's plan reads an item; gives what the layer answers.
    pub(super) fn read(
        service: &mut crate::Service,
        run: Token,
        item: skein_forge_setup::item::Item,
    ) -> Option<Secret> {
        let host::Answer::Read(value) = Self::need(service, run, host::Need::Read(item)) else { panic!("a read") };
        value
    }
    /// Ends the run as its plan does, and settles the layer's work on it.
    pub(super) fn end(service: &mut crate::Service, event: host::Event) {
        service.engine.as_mut().unwrap().setup.above.push(event);
        for _ in 0_u32..8 {
            Self::pass(service);
        }
    }
}
fn local_service(config: fixtures::ConfiguredEngine, store: crate::store::Store) -> crate::Service {
    fixtures::configured_service_with_store(config, &fixtures::seeds(), None, fixtures::forge_runtime(), Some(store))
        .unwrap()
}
fn restore_local(service: &mut crate::Service) {
    restore_local_with_file(service, true);
}
fn restore_local_with_file(service: &mut crate::Service, absent: bool) {
    // The generic kernel refuses unhandled network connects. Hold local work
    // until service admission opens, then give its real setup streams to Face.
    // domain/root-restart.md, 1.1 holds effects through the durable mark; the service pass
    // publishes the held sign-in link after observing decisions open.
    let pending = match service.engine.as_mut().unwrap().setup.lifecycle.local_mut(1) {
        Some(local) => {
            let pending = local.pending;
            local.pending = false;
            Some(pending)
        }
        None => None,
    };
    for _ in 0_u32..4096 {
        fixtures::turn(service);
        let engine = service.engine.as_mut().unwrap();
        if engine.domain.ready() && engine.clients.starting.is_none() {
            if let Some(pending) = pending {
                engine.setup.lifecycle.local_mut(1).unwrap().pending = pending;
            }
            crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
            advance(engine);
            if absent && let Some(read) = service.take_handover_read() {
                service.handover_read(read.forge, read.run, Ok(None));
                let engine = service.engine.as_mut().unwrap();
                crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
                advance(engine);
            }
            return;
        }
    }
    let engine = service.engine.as_ref().unwrap();
    panic!(
        "root restore completes: end={:?}, step={:?}, settings={:?}, header={:?}",
        service.end(),
        engine.domain.start_phase(),
        engine.domain.start_stop(),
        engine.domain.deployment(),
    );
}
fn assert_person(engine: &crate::engine::Engine, expected: Option<domain::PersonAnswer>) {
    let mut found = None;
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::PersonOf { forge, answer } = event.as_ref()
        {
            assert!(found.is_none(), "one person answer per run");
            assert_eq!(*forge, 1);
            found = Some(*answer);
        }
    }
    assert_eq!(found, expected);
}
fn local_sent(service: &mut crate::Service, face: &mut Face, path: &[u8]) {
    face.sent(service);
    assert!(contains(&face.wire.received, path), "wanted path {path:?}");
}
fn reconcile_to_repository(service: &mut crate::Service, face: &mut Face) {
    local_sent(service, face, b"GET /api/v1/user ");
    assert!(contains(&face.wire.received, b"test-admin"));
    face.reply(service, br#"{"id":1,"login":"temper-admin","is_admin":true}"#);
    local_sent(service, face, b"GET /api/v1/users/temper ");
    face.reply(service, br#"{"id":42,"login":"temper","full_name":"temper:bot","is_admin":false}"#);
    for token in [b"test-api".as_slice(), b"test-git"] {
        local_sent(service, face, b"GET /api/v1/user ");
        assert!(contains(&face.wire.received, token));
        face.reply(service, br#"{"id":42,"login":"temper"}"#);
    }
    local_sent(service, face, b"GET /api/v1/repositories/41 ");
    face.reply(service, br#"{"id":41,"owner":{"id":1,"login":"demo"},"name":"widget","object_format_name":"sha1","default_branch":"main","default_merge_style":"merge","allow_merge_commits":true,"allow_squash_merge":true,"allow_rebase":true,"html_url":"http://127.0.0.1:9/demo/widget"}"#);
    local_sent(service, face, b"/collaborators/temper/permission ");
}
#[test]
#[expect(clippy::too_many_lines, reason = "one durable local setup checks the person answer and recorded bot")]
fn kept_local_records_wait_for_restore_done_and_origin_before_connecting_as_the_recorded_bot() {
    for (fake, person, expected) in [
        (false, true, Some(domain::PersonAnswer::Is(122))),
        (false, false, Some(domain::PersonAnswer::Gone)),
        (true, false, None),
    ] {
        let mut service = local_service(local_config(true, fake), local_store(true));
        Plays::script(&mut service);
        let engine = service.engine.as_mut().unwrap();
        load_records(engine);
        advance(engine);
        assert!(engine.setup.runs.is_empty(), "no Reconcile before root restore");
        assert!(engine.forge.starts.is_empty());
        assert!(engine.domain.adopted_ids(1).is_empty());
        restore_local(&mut service);
        assert_eq!(service.engine.as_ref().unwrap().domain.adopted_ids(1).as_ref(), &[41]);
        let engine = service.engine.as_mut().unwrap();
        let before = (engine.setup.io.len(), engine.setup.runs.len(), engine.setup.writes.len());
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
        assert_eq!(
            (engine.setup.io.len(), engine.setup.runs.len(), engine.setup.writes.len()),
            before,
            "a second restore iterate changes no local setup work"
        );
        // A completed walk is never repeated, including for an already stopped local start.
        engine.setup.lifecycle.local_mut(1).unwrap().restored = false;
        lifecycle::restored(engine);
        assert!(!engine.setup.lifecycle.local(1).unwrap().restored);
        engine.setup.lifecycle.local_mut(1).unwrap().restored = true;
        // The reconcile's plan (skein-forge-setup's Reconcile) reads the kept admin token and ends with the
        // given person it found: present, gone, or none asked of a fake forge.
        let (run, plan) = Plays::next(&mut service);
        let host::Plan::Reconcile { forge: 1, adopted } = plan else { panic!("a reconcile: {plan:?}") };
        assert_eq!(adopted.as_ref(), &[41]);
        assert_eq!(
            Plays::read(&mut service, run, skein_forge_setup::item::Item::AdminToken).unwrap().expose(),
            b"test-admin"
        );
        assert!(service.engine.as_ref().unwrap().forge.starts.is_empty(), "held Reconcile has no access");
        assert!(service.engine.as_ref().unwrap().setup.writes.is_empty(), "no Origin before Done");
        let outcome = if fake {
            reconcile::Outcome::Nothing
        } else {
            reconcile::Outcome::Person { id: if person { core::num::NonZeroU64::new(122) } else { None } }
        };
        crate::engine::answer(service.engine.as_mut().unwrap()); // Drain root reads before holding the Origin write.
        service.engine.as_mut().unwrap().setup.above.push(host::Event::Done { run, outcome });
        advance(service.engine.as_mut().unwrap());
        let engine = service.engine.as_mut().unwrap();
        assert_person(engine, expected);
        assert_eq!(engine.setup.writes.len(), 1);
        let write = engine.setup.writes.first().unwrap().1;
        assert_eq!(write.number, records::number(1, Item::Origin), "never writes AdminToken");
        assert!(engine.forge.starts.is_empty(), "Origin Kept is held");
        assert!(engine.values.identities.newest(1).is_none());
        let durable = engine.store.host.above.pop();
        let Some(StoreEvent::Kept { owner }) = durable else {
            panic!("durable Origin: {durable:?}");
        };
        answer(engine, StoreEvent::Kept { owner });
        assert_eq!(engine.forge.starts.get(0).unwrap().1.user, 42);
        assert!(engine.forge.accepted.is_empty(), "Forgejo has no installation set");
        let (generation, value) = engine.values.identities.newest(1).unwrap();
        assert_eq!(generation, 1);
        let value = fixtures::decoded_identity(value);
        assert_eq!(value.login.as_ref(), if fake { b"temper".as_slice() } else { b"temper" });
        assert_eq!(
            match &value.kind {
                temper_protocol_worker_wire::v1::Kind::Forgejo(token) => &token.token,
                temper_protocol_worker_wire::v1::Kind::Github(_) => panic!("Forgejo identity"),
            },
            &Secret::new(b"test-git".as_slice().into())
        );
        let mut credentials = 0_u32;
        for event in &engine.events {
            if let root::Event::Credential { number, generation, .. } = event {
                assert_eq!((*number, *generation), (1, 1));
                credentials = credentials.checked_add(1).unwrap();
            }
        }
        assert_eq!(credentials, 1);
        lifecycle::connected(engine, 1);
        let mut connected = false;
        for event in &engine.events {
            if let root::Event::Forge(value) = event
                && let temper_engine_domain_forge::Event::Connection {
                    forge: 1,
                    state: temper_engine_domain_forge::Connection::Connected { id, login },
                } = value.as_ref()
            {
                assert_eq!(*id, 42);
                assert_eq!(login.as_ref(), b"temper");
                connected = true;
            }
        }
        assert!(connected);
        fixtures::discard_drafter_notes(&mut engine.notes);
        assert!(engine.notes.is_empty(), "no credentials in Notes");
        no_setup_events(engine);
        advance(engine);
        assert!(engine.setup.runs.is_empty(), "Forgejo does not reconcile from Connected");
        // A second start uses exactly the durable store, including its AdminToken and Origin.
        let mut store = core::mem::replace(&mut engine.store, fixtures::records_store());
        for _ in 0..store.host.above.len() {
            let _terminal = store.host.above.pop();
        }
        let mut restarted = local_service(local_config(true, fake), store);
        Plays::script(&mut restarted);
        restore_local(&mut restarted);
        let (run, plan) = Plays::next(&mut restarted);
        let host::Plan::Reconcile { forge: 1, .. } = plan else { panic!("a reconcile: {plan:?}") };
        assert_eq!(
            Plays::read(&mut restarted, run, skein_forge_setup::item::Item::AdminToken).unwrap().expose(),
            b"test-admin"
        );
    }
}

#[test]
fn local_given_uses_the_repository_capacity_no_orgs_and_configured_listener() {
    let mut config = local_config(true, false);
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    let endpoints = fixtures::configured_endpoints(&config, fixtures::forge_runtime()).unwrap();
    assert!(endpoints.forges.get(0).unwrap().access.is_none());
    let (host, _) = fixture_fixed(&config, &endpoints).unwrap();
    let entry = host.forges.get(0).unwrap();
    assert_eq!(entry.address, endpoints.forges.get(0).unwrap().address);
    let host::Kind::Forgejo(given) = &entry.kind else {
        panic!("local Given");
    };
    assert_eq!(given.limits.repositories, config.limits.forge.client.repositories);
    assert_eq!(given.limits.repositories, 3);
    assert!(given.orgs.is_empty());
    assert_eq!(given.org_owner.as_deref(), Some(b"owner".as_slice()));
    assert_eq!(given.listener, Some(([127, 0, 0, 1], 7101).into()));
    assert_eq!(fixture_setup(&config, &mut { endpoints }).unwrap().served.len(), 1);
}
/// The layer asked the plans to run nothing.
fn no_plan_started(engine: &crate::engine::Engine) {
    for request in engine.setup.script.as_ref().expect("scripted plans") {
        assert!(
            match request {
                host::Request::Run { .. } => false,
                host::Request::Add(_)
                | host::Request::Remove { .. }
                | host::Request::Answer { .. }
                | host::Request::Close
                | host::Request::Abort => true,
            },
            "refused before any plan: {request:?}"
        );
    }
}
fn local_with_other(config: fixtures::ConfiguredEngine, store: crate::store::Store) -> crate::Service {
    let mut config = config;
    let mut other = fixtures::forges().into_iter().next().unwrap();
    other.number = 2;
    other.kind = crate::settings::Kind::GitHub;
    other.api = jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 3000).into()));
    let mut without_records =
        List::with_capacity(u32::try_from(config.without_records.len()).unwrap().checked_add(1).unwrap());
    for number in config.without_records {
        without_records.push(number).unwrap();
    }
    without_records.push(2).unwrap();
    config.without_records = without_records.into_boxed();
    config.forges = Box::new([config.forges.into_iter().next().unwrap(), other]);
    let mut runtime = List::with_capacity(2);
    runtime.push(fixtures::forge_runtime().into_boxed().into_iter().next().unwrap()).unwrap();
    let mut other = fixtures::forge_runtime().into_boxed().into_iter().next().unwrap();
    other.number = 2;
    other.address = ([127, 0, 0, 1], 3000).into();
    runtime.push(other).unwrap();
    fixtures::configured_service_with_store(config, &fixtures::seeds(), None, runtime, Some(store)).unwrap()
}
fn other_progresses(service: &mut crate::Service) {
    while service.notes().pop().is_some() {}
    start(service, 77, host::Plan::Manifest { forge: 2, target: Target::Personal });
    if service.engine.as_ref().unwrap().setup.script.is_some() {
        // The other forge's plan is started, and its end reaches the root.
        let (run, plan) = Plays::next(service);
        let host::Plan::Manifest { forge: 2, .. } = plan else { panic!("the other forge's plan: {plan:?}") };
        assert_eq!(run, Token::new(77));
        service
            .engine
            .as_mut()
            .unwrap()
            .setup
            .above
            .push(host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    }
    let root::SetupEnd::Done { forge: 2, .. } = terminal(service) else {
        panic!("other forge progresses");
    };
    for (_, write) in &service.engine.as_ref().unwrap().setup.writes {
        assert_ne!(write.number, records::number(1, Item::AdminToken));
    }
}
#[test]
fn no_kept_admin_token_names_preparation_and_leaves_the_other_forge_served() {
    let mut service = local_with_other(local_config(true, false), local_store(false));
    restore_local(&mut service);
    let mut prepared = false;
    for note in service.notes().iter() {
        if let crate::Note::ForgeSetupStopped { number: 1, why: crate::SetupStopped::NotPrepared } = note {
            prepared = true;
        }
    }
    assert!(prepared);
    assert!(service.engine.as_ref().unwrap().setup.io.is_empty());
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
    other_progresses(&mut service);
}
#[test]
fn local_stops_missing_busy_and_origin_mismatch_leave_the_other_forge_served() {
    for fault in [0_u8, 1, 2, 3, 4, 5] {
        let mut store = local_store(true);
        if fault == 3 || fault == 4 {
            let origin = forge_records::origin(
                if fault == 3 {
                    skein_forge_connection::settings::Kind::GitHub
                } else {
                    skein_forge_connection::settings::Kind::Forgejo
                },
                &jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 10).into())),
            )
            .encode();
            kept_record(&mut store, 1, Item::Origin, &origin);
        }
        if fault == 5 {
            kept_record(&mut store, 1, Item::AdminToken, b"");
        }
        let mut service = local_with_other(local_config(true, false), store);
        Plays::script(&mut service);
        // Hold root restore while setting the host's admission conditions.
        load_records(service.engine.as_mut().unwrap());
        advance(service.engine.as_mut().unwrap());
        if fault == 1 {
            service.engine.as_mut().unwrap().setup.served.remove(&1);
        }
        if fault == 2 {
            service
                .engine
                .as_mut()
                .unwrap()
                .setup
                .runs
                .insert(
                    Token::new(76),
                    Run {
                        making: None,
                        words: None,
                        first: None,
                        forge: 1,
                        kind: Kind::Adopt,
                        internal: true,
                        previous: temper_engine_domain_forge::Connection::NotConnected,
                    },
                )
                .unwrap();
        }
        restore_local(&mut service);
        if fault == 0 {
            // The kept token's reconcile is refused at its admin (skein-forge-setup's Reconcile).
            let (run, plan) = Plays::next(&mut service);
            let host::Plan::Reconcile { forge: 1, .. } = plan else { panic!("a reconcile: {plan:?}") };
            let failure = reconcile::Failure {
                forge: 1,
                step: reconcile::Stage::Admin,
                subject: b"temper-admin".as_slice().into(),
                why: reconcile::Why::Refused(403),
            };
            Plays::end(&mut service, host::Event::Stop { run, failure });
        }
        let expected = match fault {
            0 => Some(crate::SetupStopped::Stopped {
                plan: crate::SetupPlan::Reconcile,
                step: crate::SetupStep { stage: reconcile::Stage::Admin, why: reconcile::Why::Refused(403) },
            }),
            1 => Some(crate::SetupStopped::Missing),
            2 => Some(crate::SetupStopped::Busy),
            _ => None,
        };
        let engine = service.engine.as_ref().unwrap();
        let mut named = false;
        for note in &engine.notes {
            named |= match (note, expected.as_ref()) {
                (crate::Note::ForgeSetupStopped { number: 1, why }, Some(expected)) => why == expected,
                (
                    crate::Note::ForgeNotConnected { number: 1, why: forge_records::NotConnected::OtherForge { .. } },
                    None,
                ) => fault != 5,
                (crate::Note::ForgeNotConnected { number: 1, why: forge_records::NotConnected::Unreadable }, None) => {
                    fault == 5
                }
                _ => false,
            };
        }
        assert!(named);
        if fault != 0 {
            no_plan_started(engine);
        }
        assert!(engine.forge.starts.is_empty());
        assert!(engine.setup.writes.is_empty());
        no_setup_events(engine);
        other_progresses(&mut service);
    }
}

fn no_setup_events(engine: &crate::engine::Engine) {
    for event in &engine.events {
        if let root::Event::Setup { .. } = event {
            panic!("admin and setup stop text never enter root events");
        }
    }
}

fn told_local(engine: &crate::engine::Engine, expected: &domain::Connection) -> bool {
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::Connection { forge: 1, state } = event.as_ref()
            && state == expected
        {
            return true;
        }
    }
    false
}
fn with_handover(token: &[u8]) -> fixtures::ConfiguredEngine {
    let mut config = local_config(true, false);
    config.setup[0].handover = Some(Secret::new(token.into()));
    config
}
fn keep_setup_record(engine: &mut crate::engine::Engine, item: Item) {
    let (&owner, write) = engine.setup.writes.first().expect("pending setup record");
    assert_eq!(write.number, records::number(1, item));
    let mut held = None;
    for _ in 0..engine.store.host.above.len() {
        let event = engine.store.host.above.pop().expect("queued store answer");
        if let StoreEvent::Kept { owner: answered } = &event
            && *answered == owner
        {
            assert!(held.replace(event).is_none(), "a record is kept once");
        } else {
            engine.store.host.above.push(event);
        }
    }
    // A normal root commit can arrive ahead of the setup record's answer.
    // Advance those owners normally, while holding this record at its fence.
    crate::engine::answer(engine);
    answer(engine, held.expect("durable setup record"));
}
fn takeover_to_kept(service: &mut crate::Service, face: &mut Face) {
    local_sent(service, face, b"GET /api/v1/user ");
    face.reply(service, br#"{"id":1,"login":"temper-admin","is_admin":true}"#);
    let engine = service.engine.as_mut().unwrap();
    assert_eq!(engine.setup.writes.len(), 1);
    assert_eq!(engine.setup.writes.first().unwrap().1.number, records::number(1, Item::AdminToken));
    assert!(service.take_handover_removal().is_none(), "no removal before Kept");
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.setup.answers.is_empty(), "Written waits for Kept");
    keep_setup_record(engine, Item::AdminToken);
    let Some((_, host::Answer::Written)) = engine.setup.answers.pop() else { panic!("Kept answers Written") };
    assert!(service.take_handover_removal().is_none(), "Kept alone does not remove");
    local_sent(service, face, b"GET /api/v1/settings/api ");
    face.reply(service, br#"{"max_response_items":50,"default_paging_num":10}"#);
    local_sent(service, face, b"GET /api/v1/admin/users/temper-admin/tokens");
}
fn takeover_done(service: &mut crate::Service, face: &mut Face) -> crate::HandoverRemoval {
    takeover_to_kept(service, face);
    face.hold_done = true;
    face.reply(service, b"[]");
    assert!(face.done.is_some());
    assert!(service.take_handover_removal().is_none(), "held Done blocks removal");
    service.engine.as_mut().unwrap().setup.above.push(face.done.take().unwrap());
    advance(service.engine.as_mut().unwrap());
    let remove = service.take_handover_removal().expect("Done requests removal");
    assert!(service.take_handover_removal().is_none(), "one correlated removal");
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
    remove
}
/// Plays the local takeover's plan (skein-forge-setup's TakeOver): it writes the handover's admin token, and
/// the layer asks the handover's removal only once the token is kept and the plan is done.
fn played_takeover(service: &mut crate::Service) -> crate::HandoverRemoval {
    let (run, plan) = Plays::next(service);
    let host::Plan::TakeOver { forge: 1, admin_token } = plan else { panic!("a takeover: {plan:?}") };
    assert!(service.take_handover_removal().is_none(), "no removal before Kept");
    Plays::write(service, run, skein_forge_setup::item::Item::AdminToken, admin_token.expose());
    assert!(service.take_handover_removal().is_none(), "Kept alone does not remove");
    Plays::end(service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    let remove = service.take_handover_removal().expect("Done requests removal");
    assert!(service.take_handover_removal().is_none(), "one correlated removal");
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
    remove
}
/// Plays the local reconcile (skein-forge-setup's Reconcile) to the person it finds; the layer keeps the
/// Origin and connects as the recorded bot.
fn played_finish(service: &mut crate::Service) {
    let (run, plan) = Plays::next(service);
    let host::Plan::Reconcile { forge: 1, adopted } = plan else { panic!("a reconcile: {plan:?}") };
    assert_eq!(adopted.as_ref(), &[41], "the kept repository is reconciled");
    assert_eq!(Plays::read(service, run, skein_forge_setup::item::Item::AdminToken).unwrap().expose(), b"test-admin");
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty(), "a running reconcile has no access");
    let outcome = reconcile::Outcome::Person { id: core::num::NonZeroU64::new(122) };
    Plays::end(service, host::Event::Done { run, outcome });
    let engine = service.engine.as_mut().unwrap();
    assert_eq!(engine.forge.starts.get(0).expect("Connect after the Origin is kept").1.user, 42);
    lifecycle::connected(engine, 1);
}
fn box_started(service: &mut crate::Service) -> crate::HandoverRead {
    while service.notes().pop().is_some() {}
    let engine = service.engine.as_mut().unwrap();
    let mut out = Queue::with_capacity(3);
    engine.box_link = crate::route::box_link::Link::new(128, true);
    engine.box_link.ask(1, Token::new(456), &mut out);
    crate::route::box_link::drain(engine, &mut out);
    engine.box_link.write = None;
    engine.box_link.read(b"started 1\n", &mut out);
    crate::route::box_link::drain(engine, &mut out);
    assert!(told_local(engine, &domain::Connection::Connecting));
    service.take_handover_read().expect("box preparation requests the handover")
}
#[test]
fn takeover_waits_for_kept_done_and_correlated_removal_before_restored_reconcile() {
    let mut service = local_with_other(with_handover(b"test-admin"), local_store(false));
    Plays::script(&mut service);
    restore_local(&mut service);
    let remove = played_takeover(&mut service);
    other_progresses(&mut service);
    service.handover_removed(2, remove.run, Ok(()));
    advance(service.engine.as_mut().unwrap());
    service.handover_removed(1, Token::new(0), Ok(()));
    advance(service.engine.as_mut().unwrap());
    let lifecycle::FileStep::Removing { .. } = service.engine.as_ref().unwrap().setup.lifecycle.local(1).unwrap().file
    else {
        panic!("unrelated removal answers change nothing")
    };
    service.handover_removed(1, remove.run, Ok(()));
    advance(service.engine.as_mut().unwrap());
    played_finish(&mut service);
    let engine = service.engine.as_mut().unwrap();
    assert_eq!(engine.values.identities.newest(1).unwrap().0, 1);
    engine.forge.starts.clear();
    engine.forge_records.rows.push(
        records::number(1, Item::GitToken),
        Secret::new(records::encode(Item::GitToken, b"replacement-git").unwrap().into_boxed_slice()),
        engine.setup.value_bytes,
    );
    lifecycle::connect_local(engine, 1);
    assert_eq!(engine.values.identities.newest(1).unwrap().0, 2, "every local connect puts the current git token");
    let identity = fixtures::decoded_identity(engine.values.identities.newest(1).unwrap().1);
    let temper_protocol_worker_wire::v1::Kind::Forgejo(token) = &identity.kind else { panic!("local git identity") };
    assert!(token.token.expose() == b"replacement-git", "the next generation serves the replacement");
    for generation in [1, 2] {
        let mut count = 0_u32;
        for event in &engine.events {
            if let root::Event::Credential { number: 1, generation: found, .. } = event
                && *found == generation
            {
                count = count.checked_add(1).unwrap();
            }
        }
        assert_eq!(count, 1);
    }
}
#[test]
fn restart_always_takes_a_present_handover_even_when_the_record_differs() {
    for next in [Some(b"test-admin".as_slice()), Some(b"different-admin".as_slice()), None] {
        let mut service = local_service(with_handover(b"test-admin"), local_store(false));
        Plays::script(&mut service);
        restore_local(&mut service);
        let remove = played_takeover(&mut service);
        service.handover_removed(1, remove.run, Err(21_i32));
        advance(service.engine.as_mut().unwrap());
        let engine = service.engine.as_mut().unwrap();
        assert!(engine.forge.starts.is_empty());
        assert!(engine.setup.runs.is_empty(), "failed removal blocks reconcile");
        let store = core::mem::replace(&mut engine.store, fixtures::records_store());
        let config = match next {
            Some(value) => with_handover(value),
            None => local_config(true, false),
        };
        let mut restarted = local_service(config, store);
        Plays::script(&mut restarted);
        restore_local(&mut restarted);
        let engine = restarted.engine.as_ref().unwrap();
        let kind = engine.setup.runs.first().unwrap().1.kind;
        assert_eq!(kind, if next.is_some() { Kind::LocalTakeOver } else { Kind::LocalReconcile });
        if let Some(value) = next {
            let remove = played_takeover(&mut restarted);
            let engine = restarted.engine.as_ref().unwrap();
            assert!(
                engine.forge_records.rows.forge(1).unwrap().get(Item::AdminToken).unwrap() == value,
                "the present handover replaces the record"
            );
            restarted.handover_removed(1, remove.run, Ok(()));
            advance(restarted.engine.as_mut().unwrap());
            assert_eq!(restarted.engine.as_ref().unwrap().setup.runs.first().unwrap().1.kind, Kind::LocalReconcile);
        }
    }
}
#[test]
fn an_asked_forge_takes_its_handover_at_started_and_connects() {
    let mut config = local_config(true, false);
    config.setup[0].entry.asked = true;
    let mut service = local_service(config, local_store(false));
    Plays::script(&mut service);
    restore_local(&mut service);
    assert!(!service.engine.as_ref().unwrap().setup.lifecycle.local(1).unwrap().pending);
    let engine = service.engine.as_ref().unwrap();
    assert!(
        told_local(engine, &domain::Connection::NotSetUp)
            || engine.domain.forge_connection(1) == domain::Connection::NotSetUp,
        "the stopped local start preserves the client's setup offer"
    );
    let read = box_started(&mut service);
    assert!(service.take_handover_read().is_none());
    service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
    advance(service.engine.as_mut().unwrap());
    let remove = played_takeover(&mut service);
    service.handover_removed(1, remove.run, Ok(()));
    advance(service.engine.as_mut().unwrap());
    played_finish(&mut service);
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.values.identities.newest(1).unwrap().0, 1);
    assert!(told_local(engine, &domain::Connection::Connected { id: 42, login: b"temper".as_slice().into() }));
}
#[test]
fn a_takeover_that_stops_at_started_fails_naming_its_step_and_keeps_the_file() {
    let mut service = local_with_other(local_config(true, false), local_store(false));
    restore_local(&mut service);
    let read = box_started(&mut service);
    service.handover_read(1, read.run, Ok(Some(Secret::new(Box::new([])))));
    advance(service.engine.as_mut().unwrap());
    advance(service.engine.as_mut().unwrap());
    assert!(service.take_handover_removal().is_none());
    let engine = service.engine.as_ref().unwrap();
    assert!(told_local(
        engine,
        &domain::Connection::SetUpFailed { why: b"taking the handover: Admin: Missing".as_slice().into() }
    ));
    assert!(engine.forge.starts.is_empty());
    other_progresses(&mut service);
}
#[test]
fn a_failed_removal_at_started_blocks_reconcile_and_the_next_ask_takes_it_over_again() {
    let mut service = local_service(local_config(true, false), local_store(false));
    Plays::script(&mut service);
    restore_local(&mut service);
    for attempt in 0_u32..2 {
        let read = box_started(&mut service);
        service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
        advance(service.engine.as_mut().unwrap());
        let remove = played_takeover(&mut service);
        service.handover_removed(1, remove.run, if attempt == 1 { Ok(()) } else { Err(21_i32) });
        advance(service.engine.as_mut().unwrap());
        let engine = service.engine.as_ref().unwrap();
        assert!(engine.forge.starts.is_empty());
        if attempt == 0 {
            assert!(engine.setup.runs.is_empty());
            assert!(told_local(
                engine,
                &domain::Connection::SetUpFailed {
                    why: b"removing the handover: forge 1's admin_token: errno 21".as_slice().into()
                }
            ));
        } else {
            assert_eq!(engine.setup.runs.first().unwrap().1.kind, Kind::LocalReconcile);
        }
    }
}
#[test]
fn takeover_stops_missing_and_busy_keep_the_handover_and_isolate_the_forge() {
    for fault in 0_u8..4 {
        let config = if fault == 1 { with_handover(b"") } else { with_handover(b"test-admin") };
        let mut service = local_with_other(config, local_store(false));
        Plays::script(&mut service);
        load_records(service.engine.as_mut().unwrap());
        advance(service.engine.as_mut().unwrap());
        if fault == 2 {
            service.engine.as_mut().unwrap().setup.served.remove(&1);
        }
        if fault == 3 {
            service
                .engine
                .as_mut()
                .unwrap()
                .setup
                .runs
                .insert(
                    Token::new(76),
                    Run {
                        making: None,
                        words: None,
                        first: None,
                        forge: 1,
                        kind: Kind::Adopt,
                        internal: true,
                        previous: temper_engine_domain_forge::Connection::NotConnected,
                    },
                )
                .unwrap();
        }
        restore_local(&mut service);
        if fault <= 1 {
            // The takeover's stop at its admin: refused, or with no token given (skein-forge-setup's TakeOver).
            let (run, plan) = Plays::next(&mut service);
            let host::Plan::TakeOver { forge: 1, .. } = plan else { panic!("a takeover: {plan:?}") };
            let why = if fault == 0 { reconcile::Why::Refused(403) } else { reconcile::Why::Missing };
            let failure = reconcile::Failure {
                forge: 1,
                step: reconcile::Stage::Admin,
                subject: b"temper-admin".as_slice().into(),
                why,
            };
            Plays::end(&mut service, host::Event::Stop { run, failure });
        }
        let expected = match fault {
            0 | 1 => crate::SetupStopped::Stopped {
                plan: crate::SetupPlan::TakeOver,
                step: crate::SetupStep {
                    stage: reconcile::Stage::Admin,
                    why: if fault == 0 { reconcile::Why::Refused(403) } else { reconcile::Why::Missing },
                },
            },
            2 => crate::SetupStopped::Missing,
            3 => crate::SetupStopped::Busy,
            _ => unreachable!(),
        };
        let engine = service.engine.as_ref().unwrap();
        let mut named = false;
        for note in &engine.notes {
            if let crate::Note::ForgeSetupStopped { number: 1, why } = note {
                named |= *why == expected;
            }
        }
        assert!(named, "fault {fault} has its typed failure");
        assert!(engine.forge.starts.is_empty());
        assert!(engine.setup.lifecycle.local(1).unwrap().handover.is_none(), "stops discard the staged secret");
        assert!(service.take_handover_removal().is_none(), "stops retain the file");
        other_progresses(&mut service);
    }
}
#[test]
fn unreadable_or_missing_handover_at_started_is_a_named_retryable_failure() {
    for answer in [Ok(None), Err(crate::HandoverUnread::Unsafe(skein_io::file::Unsafe::Link))] {
        let mut service = local_service(local_config(true, false), local_store(false));
        restore_local(&mut service);
        let read = box_started(&mut service);
        service.handover_read(1, read.run, answer);
        advance(service.engine.as_mut().unwrap());
        let engine = service.engine.as_ref().unwrap();
        let mut failed = false;
        for event in &engine.events {
            if let root::Event::Forge(event) = event
                && let domain::Event::Connection { forge: 1, state: domain::Connection::SetUpFailed { why } } =
                    event.as_ref()
            {
                failed |= why.as_ref() == b"the box's preparation left no handover"
                    || why.starts_with(b"the handover is unreadable: forge 1's admin_token: ");
            }
        }
        assert!(failed);
        assert!(engine.setup.runs.is_empty());
        assert!(service.take_handover_removal().is_none());
        let read = box_started(&mut service);
        service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
        advance(service.engine.as_mut().unwrap());
        assert_eq!(service.engine.as_ref().unwrap().setup.runs.first().unwrap().1.kind, Kind::LocalTakeOver);
    }
}
#[test]
fn closing_discards_pending_file_correlations_and_late_answers() {
    for removal in [false, true] {
        let mut service = local_service(local_config(true, false), local_store(false));
        Plays::script(&mut service);
        restore_local(&mut service);
        let read = box_started(&mut service);
        let run = if removal {
            service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
            advance(service.engine.as_mut().unwrap());
            played_takeover(&mut service).run
        } else {
            read.run
        };
        service.engine.as_mut().unwrap().setup.close();
        service.handover_read(1, run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
        advance(service.engine.as_mut().unwrap());
        service.handover_removed(1, run, Ok(()));
        advance(service.engine.as_mut().unwrap());
        assert!(service.take_handover_read().is_none());
        assert!(service.take_handover_removal().is_none());
        assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the diagnostic protocol test checks UTF-8 after truncation")]
fn setup_reasons_fit_the_wire_at_a_character_boundary() {
    let mut text = skein_lib::Writer::new(257);
    text.put(&[b'x'; 255]).unwrap();
    text.put("é".as_bytes()).unwrap();
    for (text, length) in [
        (Box::from([b'x'; 255].as_slice()), 255),
        (Box::from([b'x'; 256].as_slice()), 256),
        (Box::from([b'x'; 257].as_slice()), 256),
        (text.finish(), 255),
    ] {
        let reason = lifecycle::bounded_reason(text);
        assert_eq!(reason.len(), length);
        core::str::from_utf8(&reason).unwrap();
    }
}

#[test]
fn file_answers_wait_for_output_room_and_ignore_other_correlations() {
    let mut service = local_service(local_config(true, false), local_store(false));
    Plays::script(&mut service);
    restore_local(&mut service);
    let read = box_started(&mut service);
    service.handover_read(2, read.run, Ok(None));
    service.handover_read(1, Token::new(0), Ok(None));
    let lifecycle::FileStep::Reading { sent: true, .. } =
        service.engine.as_ref().unwrap().setup.lifecycle.local(1).unwrap().file
    else {
        panic!("unrelated read answers change nothing")
    };
    let engine = service.engine.as_mut().unwrap();
    while engine.notes.room() > 0 {
        engine.notes.push(crate::Note::ForgeSetupStopped { number: 2, why: crate::SetupStopped::Busy });
    }
    service.handover_read(1, read.run, Ok(Some(Secret::new(b"test-admin".as_slice().into()))));
    advance(service.engine.as_mut().unwrap());
    assert!(service.engine.as_ref().unwrap().setup.runs.is_empty(), "read waits for output room");
    while service.notes().pop().is_some() {}
    advance(service.engine.as_mut().unwrap());
    let remove = played_takeover(&mut service);
    let engine = service.engine.as_mut().unwrap();
    while engine.notes.room() > 0 {
        engine.notes.push(crate::Note::ForgeSetupStopped { number: 2, why: crate::SetupStopped::Busy });
    }
    service.handover_removed(1, remove.run, Ok(()));
    advance(service.engine.as_mut().unwrap());
    assert_eq!(service.engine.as_ref().unwrap().setup.runs.first().unwrap().1.kind, Kind::LocalRemoval);
    while service.notes().pop().is_some() {}
    advance(service.engine.as_mut().unwrap());
    assert_eq!(service.engine.as_ref().unwrap().setup.runs.first().unwrap().1.kind, Kind::LocalReconcile);
}

#[test]
fn a_missing_file_at_started_reconciles_the_kept_token_and_names_a_stop() {
    let mut service = local_with_other(local_config(true, false), local_store(true));
    Plays::script(&mut service);
    restore_local(&mut service);
    for asked in [false, true] {
        if asked {
            let read = box_started(&mut service);
            service.handover_read(1, read.run, Ok(None));
            advance(service.engine.as_mut().unwrap());
        }
        assert_eq!(service.engine.as_ref().unwrap().setup.runs.first().unwrap().1.kind, Kind::LocalReconcile);
        assert!(service.take_handover_removal().is_none());
        // The kept token's reconcile is refused at its admin (skein-forge-setup's Reconcile).
        let (run, plan) = Plays::next(&mut service);
        let host::Plan::Reconcile { forge: 1, .. } = plan else { panic!("a reconcile: {plan:?}") };
        let failure = reconcile::Failure {
            forge: 1,
            step: reconcile::Stage::Admin,
            subject: b"temper-admin".as_slice().into(),
            why: reconcile::Why::Refused(403),
        };
        Plays::end(&mut service, host::Event::Stop { run, failure });
    }
    assert!(told_local(
        service.engine.as_ref().unwrap(),
        &domain::Connection::SetUpFailed { why: b"reconciling: Admin: Refused(403)".as_slice().into() }
    ));
    other_progresses(&mut service);
}

#[path = "setup_bound_webhook.rs"]
mod bound_webhook;

#[path = "setup_admin.rs"]
mod admin_tests;

#[path = "setup_tokens.rs"]
mod tokens_tests;

#[path = "setup_create.rs"]
pub(crate) mod create_tests;

fn ended_config() -> fixtures::ConfiguredEngine {
    local_config(true, true)
}
fn ended_store() -> crate::store::Store {
    let mut store = local_store(true);
    fixtures::commit(
        &mut store,
        2,
        Box::new([root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::Forge(ended_record())) })]),
    );
    assert!(store.host.above.pop().is_some());
    store
}
#[test]
fn restored_ended_forge_without_box_skips_setup_adoption_connect_and_handover() {
    let mut config = ended_config();
    config.setup[0].handover = Some(Secret::new(b"test-admin".as_slice().into()));
    let mut service = local_service(config, ended_store());
    restore_local(&mut service);
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.domain.forge_ended(1));
    // A stale file or a pending start-time adoption cannot make the scan ready.
    engine
        .setup
        .lifecycle
        .adoptions
        .insert(1, lifecycle::Adoption { next: core::num::NonZeroU64::new(1).unwrap(), repositories: 2, files: None })
        .unwrap();
    assert!(!engine.setup.lifecycle.ready(&engine.setup.runs, engine.setup.env.limits.runs, &engine.domain));
    for _ in 0_u8..4 {
        advance(engine);
    }
    assert!(engine.setup.runs.is_empty());
    assert!(engine.setup.io.is_empty());
    assert!(engine.forge.starts.is_empty());
    lifecycle::started(engine, 1);
    lifecycle::connect_local(engine, 1);
    assert!(service.take_handover_read().is_none());
    assert!(service.take_handover_removal().is_none());
}
#[test]
fn an_end_during_handover_or_reconcile_cannot_continue_setup() {
    for during_reconcile in [false, true] {
        let mut config = ended_config();
        config.setup[0].handover = Some(Secret::new(b"test-admin".as_slice().into()));
        let mut service = local_service(config, local_store(true));
        restore_local(&mut service);
        let engine = service.engine.as_mut().unwrap();
        let run = *engine.setup.runs.first().unwrap().0;
        if during_reconcile {
            engine.setup.runs.get_mut(&run).unwrap().kind = Kind::LocalReconcile;
        }
        end_domain(engine);
        lifecycle::done(engine, run, reconcile::Outcome::Nothing);
        assert!(engine.setup.runs.is_empty());
        assert!(engine.setup.writes.is_empty());
        assert!(engine.forge.starts.is_empty());
        assert!(service.take_handover_removal().is_none());
    }
}
#[test]
fn ended_forge_calls_are_answered_locally_at_zero_cost_and_hints_are_dropped() {
    let mut service = local_service(ended_config(), ended_store());
    restore_local(&mut service);
    let engine = service.engine.as_mut().unwrap();
    while engine.events.pop().is_some() {}
    let call = Token::new(9001);
    let repository = skein_forge::api::Repository { forge: 1, repository: 41 };
    crate::route::request(
        engine,
        root::Request::Forge {
            call,
            repository,
            op: skein_forge::api::Op::Read(skein_forge::api::Read::Permission { user: 42 }),
        },
    );
    let Some(root::Event::Forge(event)) = engine.events.pop() else { panic!("immediate local answer") };
    assert_eq!(
        *event,
        domain::Event::Client(skein_forge_client::Event::Answered {
            call,
            cost: 0,
            free: 0,
            rate: None,
            result: Err(skein_forge::api::Error::NotConnected),
        })
    );
    assert!(engine.forge.above.is_empty());
    engine.forge.above.push(skein_forge_connection::Event::Hint(skein_forge_connection::hooks::Hinted {
        connection: Token::new(9002),
        hint: skein_forge::api::Hint { repository, change: skein_forge::api::Change::Item(7), key: None },
    }));
    crate::engine::forge_pass(engine);
    assert!(engine.events.is_empty());
    assert!(engine.forge.above.is_empty());
    assert!(engine.forge.starts.is_empty());
    assert!(engine.forge.io.is_empty());
}
#[test]
fn github_app_urls_use_the_clients_public_origin() {
    let public = crate::startup::application::Origin {
        scheme: crate::startup::application::Scheme::Https,
        host: Box::from(b"temper.example.com".as_slice()),
        port: Some(8443),
        name: Box::from(b"temper.example.com:8443".as_slice()),
    };
    let mut service = routing_service_at(8, Duration::from_secs(3600), Some(public));
    let state = manifest(&mut service, 1);
    let page = service.setup_page(1, &state, Time::ZERO).unwrap();
    assert!(contains(page, b"https://temper.example.com:8443/forges/1/github/redirect"));
    assert!(contains(page, b"https://temper.example.com:8443/forges/1/github/setup"));
}

#[test]
fn setup_reconciliation_waits_for_the_mark() {
    fn restarting() -> Box<crate::Service> {
        let mut store = fixtures::records_store();
        kept_record(&mut store, 1, Item::AdminToken, b"test-admin");
        let store = fixtures::reopened_store(store, &fixtures::store_limits().0);
        Box::new(fixtures::start_with_store(&[(1, 100)], Some(store)))
    }
    // The shared service restart fixture's existing iteration horizon.
    const PASSES: u32 = 256;
    let mut service = restarting();
    let config = local_config(true, false);
    let mut endpoints = fixtures::configured_endpoints(&config, fixtures::forge_runtime()).unwrap();
    let setup = fixture_setup(&config, &mut endpoints).unwrap();
    service.engine.as_mut().unwrap().setup = setup;
    service.engine.as_mut().unwrap().store.hold_mark = true;
    for _ in 0..PASSES {
        fixtures::turn(&mut service);
        if service.engine.as_ref().unwrap().store.held_mark.is_some() {
            break;
        }
    }
    let engine = service.engine.as_mut().unwrap();
    assert!(
        engine.store.held_mark.is_some(),
        "end {:?}, room {}, restart {:?}, ready {}",
        engine.end,
        engine.room(),
        engine.domain.start_phase(),
        engine.domain.ready()
    );
    assert!(!engine.setup.lifecycle.startup_restored());
    assert!(engine.setup.component.is_none());
    assert!(engine.setup.runs.is_empty());
    assert!(engine.setup.io.is_empty());
    assert!(lifecycle::take_read(engine).is_none(), "no handover read before the durable mark");
    let mark = engine.store.held_mark.take().unwrap();
    engine.store.hold_mark = false;
    engine.store.down(mark).expect("fixture store request admitted");
    for _ in 0..PASSES {
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
        if engine.setup.lifecycle.startup_restored() && engine.setup.component.is_some() {
            break;
        }
    }
    assert!(engine.store.host.mark_durable());
    assert!(engine.setup.lifecycle.startup_restored());
    assert!(engine.setup.component.is_some());
    assert!(engine.setup.runs.is_empty(), "the handover read precedes reconciliation");
    let read = lifecycle::take_read(engine).expect("startup handover read after the durable mark");
    lifecycle::read(engine, read.forge, read.run, Ok(None));
    for _ in 0..PASSES {
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
        if !engine.setup.runs.is_empty() {
            break;
        }
    }
    assert_eq!(engine.setup.runs.len(), 1, "one configured reconciliation");
    for _ in 0..PASSES {
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
    }
    assert_eq!(engine.setup.runs.len(), 1, "no second reconciliation while its file answer is held");
}

#[test]
fn forget_drops_the_forge_from_host_and_lifecycle() {
    let mut service = service(8, Duration::from_secs(3600));
    let state = manifest(&mut service, 1);
    let engine = service.engine.as_mut().expect("engine");
    engine.setup.lifecycle.reconcile.insert(1, lifecycle::Reconcile::GitHub).unwrap();
    engine
        .setup
        .lifecycle
        .installations
        .insert((1, 7), domain::Installation { account: None, suspended: false, stray: true })
        .unwrap();
    let held = Token::new(93);
    engine
        .setup
        .public
        .insert(held, public::Caller::Install { forge: 1, request: Token::new(91), back: None })
        .unwrap();
    engine.setup.held.push(Held { run: held, forge: 1, until: Time::ZERO });
    forget(engine, 1);
    assert!(engine.setup.public.is_empty());
    assert!(engine.setup.held.is_empty());
    assert!(!engine.setup.served.contains_key(&1));
    assert!(!engine.setup.lifecycle.reconcile.contains_key(&1));
    assert!(!engine.setup.lifecycle.installations.contains_key(&(1, 7)));
    assert!(engine.setup.page(1, &state, Time::ZERO).is_none());
    start(&mut service, 19, host::Plan::Manifest { forge: 1, target: Target::Personal });
    let root::SetupEnd::Stopped { forge: 1, .. } = terminal(&mut service) else {
        panic!("forgotten forge is not served")
    };
}

#[test]
fn an_event_for_a_forgotten_forge_is_ignored() {
    let mut service = service(8, Duration::from_secs(3600));
    start(&mut service, 1, host::Plan::Install { forge: 1 });
    let engine = service.engine.as_mut().expect("engine");
    forget(engine, 1);
    let before = engine.events.len();
    engine
        .setup
        .above
        .push(host::Event::Need { run: Token::new(1), need: host::Need::Read(skein_forge_setup::item::Item::AppSlug) });
    engine.setup.above.push(host::Event::Done { run: Token::new(1), outcome: reconcile::Outcome::Nothing });
    lifecycle::installation(engine, 1, 7, None, skein_forge_connection::Change::Created);
    advance(engine);
    assert_eq!(engine.events.len(), before);
    assert!(engine.setup.runs.is_empty());
    assert!(engine.setup.lifecycle.installations.is_empty());
}

fn runtime_config() -> fixtures::ConfiguredEngine {
    use temper_forge_setup::{machine, setup};
    let mut config = fixtures::configured_engine();
    let setup::Mode::Owned(owned) = fixtures::owned_setup(2).entry.mode else { panic!("owned fixture") };
    config.setups = Box::new([(
        2,
        temper_forge_setup::setup_file::SetupFile::Owned(machine::OwnedMachine {
            sign_in: None,
            listen: owned.listen,
            remote: b"http://127.0.0.1:9".as_slice().into(),
            person: owned.person,
            public: owned.public,
            fetch: owned.fetch,
            forgejo: owned.forgejo,
            runner: owned.runner,
        }),
    )]);
    config.directories = jig_protocol_config::Directories::given(b"/config", b"/data", b"/cache").unwrap();
    fixtures::fill_files(&mut config);
    config
}
fn runtime_record(kind: domain::Kind, mode: domain::Mode) -> domain::ForgeRecord {
    domain::ForgeRecord {
        person: None,
        git_program: None,
        link_client: None,
        number: 2,
        kind,
        mode,
        state: domain::ForgeState::Kept,
        place: domain::Place {
            api: domain::Address { host: b"127.0.0.1".as_slice().into(), port: 9, tls: None },
            git: b"http://127.0.0.1:9".as_slice().into(),
            web: Some(b"http://127.0.0.1:9".as_slice().into()),
        },
        read_only: false,
        bot: domain::Bot {
            login: b"kept-bot".as_slice().into(),
            name: b"Kept Bot".as_slice().into(),
            email: b"bot@example.invalid".as_slice().into(),
        },
        asked: mode == domain::Mode::Owned,
        first: None,
    }
}
fn insert_runtime_forge(engine: &mut crate::engine::Engine, record: &domain::ForgeRecord) {
    fixtures::restore_forge(engine, record.clone());
    let mut source = fixtures::forges().into_iter().next().unwrap();
    source.number = record.number;
    source.identity = u32::from(record.number);
    source.mode = record.mode;
    source.kind = match record.kind {
        domain::Kind::Forgejo => crate::settings::Kind::Forgejo,
        domain::Kind::GitHub => crate::settings::Kind::GitHub,
    };
    source.api = jig_protocol_config::Address::Host { name: b"127.0.0.1".as_slice().into(), port: 9 };
    source.web = record.place.web.clone();
    source.git = record.place.git.clone();
    source.transport = crate::settings::Transport::Plaintext;
    assert!(engine.workers.forges.insert(source));
    root::step(
        &mut engine.domain,
        &engine.env,
        root::Event::Forge(Box::new(domain::Event::Restore { record: domain::Stored::Forge(record.clone()) })),
    );
}
#[path = "setup_start.rs"]
mod start_tests;

#[test]
fn a_kept_fake_file_takes_its_repository_from_the_service_story() {
    use temper_forge_setup::{machine::BoxKind, setup::Mode, setup_file};
    let mut config = runtime_config();
    let record = runtime_record(domain::Kind::Forgejo, domain::Mode::Fake);
    let file = setup_file::chosen(BoxKind::Fake, record.place.api.port, b"ada", false, &config.directories)
        .expect("kept fake file");
    config.setups = Box::new([(record.number, file)]);
    let mut demo = fixtures::demo();
    demo.story.owner = b"studio".as_slice().into();
    demo.story.name = b"canvas".as_slice().into();
    demo.story.landing = b"stable".as_slice().into();
    config.demo = Some(demo);
    let service = local_service(config, local_store(false));
    let engine = service.engine.as_ref().unwrap();
    let runtime = engine.setup.runtime.as_ref().unwrap();
    for (demo, expected) in [
        (engine.demo.as_ref(), (b"studio".as_slice(), b"canvas".as_slice(), b"stable".as_slice())),
        (None, (b"playground".as_slice(), b"widget".as_slice(), b"main".as_slice())),
    ] {
        let entry = runtime.entry(&record, demo).expect("composed fake entry");
        let Mode::Fake(entry) = entry.mode else { panic!("fake entry") };
        let [repo] = entry.repositories.as_ref() else { panic!("one seed repository") };
        assert_eq!((entry.owner.as_ref(), repo.name.as_ref(), repo.landing.as_ref()), expected);
    }
}
#[test]
fn a_kept_owned_record_is_served_by_the_host_with_its_entry() {
    let mut service = local_service(runtime_config(), local_store(false));
    let record = runtime_record(domain::Kind::Forgejo, domain::Mode::Owned);
    let engine = service.engine.as_mut().unwrap();
    insert_runtime_forge(engine, &record);
    keep(engine, &record);
    let (settings, _) = engine.setup.pending.as_ref().unwrap();
    let mut given = None;
    for forge in &settings.forges {
        if forge.number() == 2 {
            given = forge.forgejo();
        }
    }
    let given = given.unwrap();
    assert_eq!(given.bot_login.as_ref(), b"kept-bot");
    assert_eq!(given.bot_email.as_ref(), b"bot@example.invalid");
    assert!(given.orgs.is_empty());
    let local = engine.setup.lifecycle.local(2).unwrap();
    assert_eq!(local.path.as_ref(), b"/data/forge-2/admin_token");
    assert_eq!(local.identity.number, 2);
    assert_eq!(local.identity.forge, 2);
    assert_eq!(local.identity.login, record.bot.login);
    assert_eq!(local.identity.author.name, record.bot.name);
    assert_eq!(local.identity.author.email, record.bot.email);
    load_records(engine);
    advance(engine);
    assert!(engine.setup.component.is_some());
    let run = Token::new(94);
    engine.setup.down(host::Request::Run {
        run,
        plan: host::Plan::TakeOver { forge: 2, admin_token: Secret::new(b"admin".as_slice().into()) },
    });
    let Some(skein_io::Request::Connect { .. }) = engine.setup.io.pop() else {
        panic!("kept forge starts its setup connection")
    };
}
#[test]
fn a_kept_github_record_serves_its_routes() {
    let mut service = service(8, Duration::from_secs(3600));
    let record = runtime_record(domain::Kind::GitHub, domain::Mode::Connected);
    let engine = service.engine.as_mut().unwrap();
    insert_runtime_forge(engine, &record);
    keep(engine, &record);
    keep(engine, &record);
    let Some(lifecycle::Reconcile::GitHub) = engine.setup.lifecycle.reconcile.get(&2) else {
        panic!("kept GitHub lifecycle")
    };
    start(&mut service, 94, host::Plan::Manifest { forge: 2, target: Target::Personal });
    let root::SetupEnd::Done { outcome: root::SetupOutcome::Manifest { state }, .. } = terminal(&mut service) else {
        panic!("runtime manifest")
    };
    let page = service.setup_page(2, &state, Time::ZERO).unwrap();
    for route in
        [b"/forges/2/github/redirect".as_slice(), b"/forges/2/github/setup", b"http://127.0.0.1:9/settings/apps/new"]
    {
        assert!(contains(page, route));
    }
}
#[test]
fn the_intent_comes_from_the_record_after_a_restart() {
    for mode in [domain::Mode::Owned, domain::Mode::Fake, domain::Mode::Managed] {
        let mut record = runtime_record(domain::Kind::Forgejo, mode);
        record.first = Some(domain::FirstIntent::Empty(domain::EmptyIntent {
            playground: true,
            sample: true,
            org: b"kept-org".as_slice().into(),
            repository: b"kept-repository".as_slice().into(),
            label: b"kept-label".as_slice().into(),
        }));
        for _restart in 0_u32..2 {
            let mut service = local_service(runtime_config(), local_store(false));
            let engine = service.engine.as_mut().unwrap();
            insert_runtime_forge(engine, &record);
            keep(engine, &record);
            let local = engine.setup.lifecycle.local(2).unwrap();
            let first = local.first.as_ref().unwrap();
            assert_eq!(first.org.as_ref(), b"kept-org");
            assert_eq!(first.repository.as_ref(), b"kept-repository");
            assert_eq!(first.label.as_ref(), b"kept-label");
            assert!(first.playground);
            assert!(first.sample);
            if mode == domain::Mode::Fake {
                assert_eq!(local.trigger, lifecycle::Trigger::StartFake);
            }
            load_records(engine);
            advance(engine);
            let run = Token::new(983);
            engine
                .setup
                .runs
                .insert(
                    run,
                    Run {
                        making: None,
                        words: None,
                        first: None,
                        forge: 2,
                        kind: Kind::LocalReconcile,
                        internal: true,
                        previous: domain::Connection::NotConnected,
                    },
                )
                .unwrap();
            lifecycle::kept(engine, Purpose::LocalOrigin(run));
            let active = engine.setup.runs.first().unwrap().1;
            assert_eq!(active.kind, Kind::LocalCreate);
            let first = active.first.as_ref().unwrap();
            assert_eq!(first.org.as_ref(), b"kept-org");
            assert_eq!(first.repository.as_ref(), b"kept-repository");
            assert!(first.sample);
            keep(engine, &record);
            assert!(
                engine.setup.lifecycle.local(2).unwrap().first.is_none(),
                "keeping a consumed intent never starts another Create"
            );
        }
    }
}

fn tls_github_service(address: core::net::SocketAddr) -> crate::Service {
    let mut config = fixtures::engine();
    fixtures::fill_files(&mut config);
    let mut service = crate::Service::engine(config, &fixtures::seeds(), None, List::with_capacity(0)).unwrap();
    service.engine.as_mut().unwrap().store = fixtures::marked_store();
    let (_, endpoints) = tls_forges();
    let endpoint = endpoints.into_boxed().into_iter().next().unwrap();
    let skein_forge_connection::settings::Transport::Tls { trust, .. } = endpoint.transport else {
        panic!("fixture TLS trust")
    };
    service.configure_forge_runtime(
        crate::ForgeRuntime {
            log_family: None,
            log_origins: List::with_capacity(0),
            number: 0,
            address,
            transport: skein_forge_connection::settings::Transport::Tls {
                server_name: skein_tls::Name::new("api.github.com").unwrap(),
                trust: trust.clone(),
            },
        },
        trust,
    );
    assert!(service.engine.as_ref().unwrap().workers.forges.is_empty());
    service
}
fn tls_github_record() -> domain::ForgeRecord {
    let mut record = runtime_record(domain::Kind::GitHub, domain::Mode::Connected);
    record.place.api = domain::Address {
        host: b"api.github.com".as_slice().into(),
        port: 443,
        tls: Some(b"api.github.com".as_slice().into()),
    };
    record.place.git = b"https://github.com".as_slice().into();
    record.place.web = Some(b"https://github.com".as_slice().into());
    record
}
fn assert_github_entry_removed(service: &mut crate::Service) {
    let Some(host::Request::Remove { forge: 2 }) = service.engine.as_mut().unwrap().setup.membership.pop() else {
        panic!("setup Remove")
    };
}
#[expect(clippy::disallowed_macros, reason = "compare public TLS trust configurations without credentials")]
fn assert_tls_github_entry(service: &mut crate::Service, address: core::net::SocketAddr) {
    let engine = service.engine.as_mut().unwrap();
    let Some(host::Request::Add(entry)) = engine.setup.membership.pop() else { panic!("setup Add") };
    assert_eq!(entry.number(), 2);
    assert_eq!(entry.address, skein_io::Addr::Ip(address));
    let host::Transport::Tls { server_name, trust } = entry.transport else { panic!("setup TLS") };
    assert_eq!(server_name, skein_tls::Name::new("api.github.com").unwrap());
    assert_eq!(alloc::format!("{trust:?}"), alloc::format!("{:?}", engine.forge.roots.as_ref().unwrap()));
}
fn assert_github_paste_is_admitted(service: &mut crate::Service) {
    start(service, 95, host::Plan::Paste { forge: 2, app: core::num::NonZeroU64::new(7).unwrap() });
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.setup.runs.contains_key(&Token::new(95)), "Paste reaches the setup host: {:?}", engine.events);
    let Some(host::Event::Need { run, need: host::Need::Read(skein_forge_setup::item::Item::Pasted) }) =
        engine.setup.above.pop()
    else {
        panic!("Paste asks for the pasted App key")
    };
    assert_eq!(run, Token::new(95));
}
#[test]
fn a_kept_github_record_uses_its_resolved_tls_endpoint() {
    let address = ([192, 0, 2, 7], 443).into();
    let mut service = tls_github_service(address);
    load_routing(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let record = tls_github_record();
    fixtures::restore_forge(engine, record.clone());
    crate::forges::record(engine, record);
    start(&mut service, 94, host::Plan::Manifest { forge: 2, target: Target::Personal });
    let end = terminal(&mut service);
    let root::SetupEnd::Done { forge: 2, outcome: root::SetupOutcome::Manifest { .. } } = end else {
        panic!("resolved runtime GitHub serves its manifest: {end:?}")
    };
    assert_tls_github_entry(&mut service, address);
    assert_github_paste_is_admitted(&mut service);
}
#[test]
fn a_github_record_restored_at_start_uses_its_resolved_tls_endpoint() {
    let address = ([192, 0, 2, 7], 443).into();
    let mut service = tls_github_service(address);
    let engine = service.engine.as_mut().unwrap();
    let record = tls_github_record();
    fixtures::restore_forge(engine, record.clone());
    crate::forges::record(engine, record);
    let (settings, _) = service.engine.as_ref().unwrap().setup.pending.as_ref().unwrap();
    assert_eq!(settings.forges.len(), 1, "the restored forge has a pending setup entry");
    load_routing(&mut service);
    assert_github_entry_removed(&mut service);
    assert_tls_github_entry(&mut service, address);
    assert_github_paste_is_admitted(&mut service);
}
#[test]
fn a_waiting_github_setup_run_is_released_with_its_entry_on_the_records_port() {
    for kept_while_serving in [false, true] {
        let mut service = tls_github_service(crate::forge::HELD_ADDRESS);
        if kept_while_serving {
            load_routing(&mut service);
            service.engine.as_mut().unwrap().forge.serving = Some(());
        }
        let engine = service.engine.as_mut().unwrap();
        let mut record = tls_github_record();
        record.place.api.port = 8443;
        fixtures::restore_forge(engine, record.clone());
        crate::route::request(engine, root::Request::ForgeKept(Box::new(record)));
        if !kept_while_serving {
            assert!(engine.unresolved_github().is_none());
            assert!(engine.unresolved().is_empty());
            load_routing(&mut service);
            service.engine.as_mut().unwrap().forge.serving = Some(());
        }
        let engine = service.engine.as_mut().unwrap();
        assert_eq!(engine.setup.served.get(&2).unwrap().address, skein_io::Addr::Ip(crate::forge::HELD_ADDRESS));
        for _ in 0..engine.setup.membership.len() {
            let _initial = engine.setup.membership.pop();
        }
        let before = engine.events.len();
        start(&mut service, 94, host::Plan::Manifest { forge: 2, target: Target::Personal });
        let engine = service.engine.as_mut().unwrap();
        assert!(!engine.setup.staged.contains_key(&Token::new(94)));
        assert!(engine.setup.runs.is_empty());
        assert!(engine.setup.above.is_empty());
        assert!(engine.setup.io.is_empty());
        assert!(engine.forge.starts.is_empty());
        assert!(engine.notes.is_empty());
        assert_eq!(engine.forge.github_waiting.get(&2).unwrap().plans.len(), 1);
        assert_eq!(engine.events.len(), before, "asking the waiting run emits no terminal");
        advance(engine);
        assert_eq!(engine.events.len(), before, "the waiting run neither ends nor reaches the host");
        engine.resolved_github(b"api.github.com", Some(([192, 0, 2, 7], 443).into()));
        let address = ([192, 0, 2, 7], 8443).into();
        assert_github_entry_removed(&mut service);
        assert_tls_github_entry(&mut service, address);
        let root::SetupEnd::Done { forge: 2, outcome: root::SetupOutcome::Manifest { .. } } = terminal(&mut service)
        else {
            panic!("the waiting manifest goes down once answered")
        };
        assert_github_paste_is_admitted(&mut service);
    }
}

#[test]
fn a_failed_github_api_ends_waiting_and_later_setup_runs_unreachable() {
    let mut service = tls_github_service(crate::forge::HELD_ADDRESS);
    let engine = service.engine.as_mut().unwrap();
    let record = tls_github_record();
    fixtures::restore_forge(engine, record.clone());
    crate::forges::record(engine, record);
    load_routing(&mut service);
    service.engine.as_mut().unwrap().forge.serving = Some(());
    start(&mut service, 94, host::Plan::Manifest { forge: 2, target: Target::Personal });
    service.engine.as_mut().unwrap().resolved_github(b"api.github.com", None);
    for run in [94, 95] {
        if run == 95 {
            start(&mut service, run, host::Plan::Install { forge: 2 });
        }
        let root::SetupEnd::Stopped { forge: 2, reason } = terminal(&mut service) else {
            panic!("failed API ends the run")
        };
        assert_eq!(reason.as_ref(), b"unreachable: api.github.com");
    }
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.setup.runs.is_empty());
    assert!(engine.setup.io.is_empty());
    assert!(engine.forge.starts.is_empty());
    assert!(engine.unresolved_github().is_none());
}

#[test]
fn a_new_github_manifest_connect_waits_for_names_then_answers_with_its_link() {
    let mut service = tls_github_service(crate::forge::HELD_ADDRESS);
    load_routing(&mut service);
    let engine = service.engine.as_mut().unwrap();
    engine.forge.serving = Some(());
    let record = tls_github_record();
    fixtures::restore_forge(engine, record.clone());
    crate::route::request(engine, root::Request::ForgeKept(Box::new(record)));
    crate::route::request(engine, root::Request::Manifest { forge: 2, request: Token::new(94), back: None });
    assert_eq!(engine.setup.public.len(), 1);
    assert!(engine.setup.runs.is_empty());
    assert!(engine.setup.above.is_empty());
    assert!(engine.setup.io.is_empty());
    engine.resolved_github(b"api.github.com", Some(([192, 0, 2, 7], 443).into()));
    for _ in 0_u32..4 {
        advance(engine);
    }
    assert!(engine.setup.public.is_empty());
    let mut linked = false;
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::ConnectAnswered { forge: 2, request, answer: domain::ConnectAnswer::Link(_) } =
                event.as_ref()
        {
            assert_eq!(*request, Token::new(94));
            linked = true;
        }
    }
    assert!(linked, "the first Connect's manifest reaches the host only after DNS answers");
}

#[test]
fn forgetting_before_the_host_starts_does_not_restore_the_forge() {
    let mut service = local_service(runtime_config(), local_store(false));
    let record = runtime_record(domain::Kind::Forgejo, domain::Mode::Owned);
    let engine = service.engine.as_mut().unwrap();
    insert_runtime_forge(engine, &record);
    keep(engine, &record);
    forget(engine, 2);
    let before = engine.events.len();
    lifecycle::started(engine, 2);
    lifecycle::connected(engine, 2);
    lifecycle::read(engine, 2, Token::new(7), Ok(None));
    lifecycle::removed(engine, 2, Token::new(7), Ok(()));
    assert_eq!(engine.events.len(), before);
    load_records(engine);
    advance(engine);
    assert!(!engine.setup.served.contains_key(&2));
    assert!(engine.setup.lifecycle.local(2).is_none());
    engine.setup.down(host::Request::Run { run: Token::new(94), plan: host::Plan::Check { forge: 2 } });
    let Some(host::Event::Stop { failure, .. }) = engine.setup.above.pop() else {
        panic!("the host no longer holds the forge")
    };
    assert_eq!(failure.forge, 2);
    assert_eq!(failure.why, reconcile::Why::Unexpected);
}

#[test]
fn a_kept_fake_reads_at_start_then_waits_for_the_box_when_the_handover_is_absent() {
    let mut config = runtime_config();
    config.setups = Box::new([(
        2,
        temper_forge_setup::setup_file::chosen(
            temper_forge_setup::machine::BoxKind::Fake,
            9,
            b"ada",
            false,
            &config.directories,
        )
        .unwrap(),
    )]);
    let mut service = local_service(config, local_store(false));
    let record = runtime_record(domain::Kind::Forgejo, domain::Mode::Fake);
    let engine = service.engine.as_mut().unwrap();
    insert_runtime_forge(engine, &record);
    keep(engine, &record);
    load_records(engine);
    lifecycle::restored(engine);
    advance(engine);
    assert!(!engine.setup.lifecycle.local(2).unwrap().pending);
    let read = lifecycle::take_read(engine).expect("startup checks for a present handover");
    assert_eq!(read.forge, 2);
    assert_eq!(read.path.as_ref(), b"/data/playground-2/admin_token");
    lifecycle::read(engine, 2, read.run, Ok(None));
    advance(engine);
    let mut not_set_up = false;
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::Connection { forge: 2, state: domain::Connection::NotSetUp } = event.as_ref()
        {
            not_set_up = true;
        }
    }
    assert!(not_set_up);
    assert!(lifecycle::take_read(engine).is_none());
    lifecycle::started(engine, 2);
    let read = lifecycle::take_read(engine).unwrap();
    assert_eq!(read.forge, 2);
    assert_eq!(read.path.as_ref(), b"/data/playground-2/admin_token");
}

pub(super) fn ended_record() -> domain::ForgeRecord {
    let mut record = runtime_record(domain::Kind::Forgejo, domain::Mode::Fake);
    record.number = 1;
    record.state = domain::ForgeState::Ended { secrets_erased: true, box_removed: true };
    record
}
pub(super) fn end_domain(engine: &mut crate::engine::Engine) {
    root::step(
        &mut engine.domain,
        &engine.env,
        root::Event::Forge(Box::new(domain::Event::Restore { record: domain::Stored::Forge(ended_record()) })),
    );
}

fn fixture_setup(
    config: &fixtures::ConfiguredEngine,
    endpoints: &mut skein_forge_connection::Settings,
) -> Result<Layer, jig_protocol_config::Problems> {
    let mut snapshot = fixtures::configured_engine();
    snapshot.engine.limits = config.limits;
    snapshot.engine.jig.limits = config.jig.limits;
    snapshot.engine.clients.public = config.clients.public.clone();
    snapshot.engine.webhooks = config.webhooks.clone();
    snapshot.forges = config.forges.clone();
    snapshot.identities = config.identities.clone();
    snapshot.setup = config.setup.clone();
    snapshot.without_records = config.without_records.clone();
    fixtures::fill_files(&mut snapshot);
    fixtures::setup_machine(&mut snapshot.engine, &snapshot.setup);
    let mut layer = prepare(&snapshot.engine, endpoints, &fixtures::seeds().crypto, false)?;
    for source in &snapshot.forges {
        let record = fixtures::configured_forge(source, &snapshot.identities, &snapshot.setup);
        runtime::keep_layer(&mut layer, source, &record, None);
    }
    layer.fixture_locals(&snapshot.setup);
    Ok(layer)
}
fn fixture_fixed(
    config: &fixtures::ConfiguredEngine,
    endpoints: &skein_forge_connection::Settings,
) -> Result<(host::Settings, host::Limits), jig_protocol_config::Problems> {
    let mut endpoints = skein_forge_connection::Settings {
        forges: List::with_capacity(endpoints.forges.len()),
        webhooks: endpoints.webhooks.clone(),
        word: endpoints.word.clone(),
        user_agent: endpoints.user_agent.clone(),
    };
    for forge in &config.forges {
        let prepared = fixtures::configured_endpoints(config, fixtures::forge_runtime());
        if let Ok(prepared) = prepared {
            for entry in prepared.forges.into_boxed() {
                if entry.number == forge.number {
                    endpoints.forges.push(entry).unwrap();
                }
            }
        }
    }
    let layer = fixture_setup(config, &mut endpoints)?;
    let (settings, _) = layer.pending.unwrap();
    Ok((settings, layer.env.limits))
}

#[path = "setup_replace.rs"]
mod replace_tests;
