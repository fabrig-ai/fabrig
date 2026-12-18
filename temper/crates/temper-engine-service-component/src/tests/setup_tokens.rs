#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "test scans captured diagnostics and inspects closed event variants"
)]
//! Connected Forgejo token admission and durable Check sequencing (temper/docs/design/protocol/forge/engine.md, 6).
use super::*;

use super::create_tests::Forge;
use jig_protocol_store::{SecretOwner, Secrets};
use temper_client_protocol_wire::v1 as w;

pub(super) struct Tokens {
    pub(super) api: Secret,
    pub(super) git: Secret,
    pub(super) hook: Secret,
}
impl Tokens {
    pub(super) fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        Self { api: random(&mut rng), git: random(&mut rng), hook: random(&mut rng) }
    }
    pub(super) fn bundle(&self, hook: bool) -> Secret {
        temper_client_domain_forge::forge::forges::pasted_tokens(
            Some(self.api.expose()),
            Some(self.git.expose()),
            if hook { Some(self.hook.expose()) } else { None },
        )
        .unwrap()
    }
    pub(super) fn scan(&self, engine: &crate::engine::Engine) {
        let forges = alloc::format!("{:?}", engine.domain.forges());
        for secret in [&self.api, &self.git, &self.hook] {
            for note in &engine.notes {
                assert!(!contains(alloc::format!("{note:?}").as_bytes(), secret.expose()));
            }
            for event in &engine.events {
                assert!(!contains(alloc::format!("{event:?}").as_bytes(), secret.expose()));
            }
            for request in &engine.requests {
                assert!(!contains(alloc::format!("{request:?}").as_bytes(), secret.expose()));
            }
            for answer in &engine.setup.answers {
                assert!(!contains(alloc::format!("{answer:?}").as_bytes(), secret.expose()));
            }
            assert!(!contains(forges.as_bytes(), secret.expose()));
        }
    }
}
fn random(rng: &mut Rng) -> Secret {
    let mut bytes = [0_u8; 32];
    for byte in &mut bytes {
        *byte = b'a'.checked_add(u8::try_from(rng.below(26)).unwrap()).unwrap();
    }
    Secret::new(Box::from(bytes))
}
fn empty_settings() -> crate::settings::Engine {
    let mut settings = fixtures::engine();
    fixtures::fill_files(&mut settings);
    settings
}
pub(super) fn owner() -> (crate::Service, Box<[u8]>) {
    owner_with(empty_settings())
}
fn owner_with(settings: crate::settings::Engine) -> (crate::Service, Box<[u8]>) {
    use jig_client_protocol_wire as j;
    use jig_domain_people as people;
    let mut store = fixtures::records_store();
    fixtures::commit(
        &mut store,
        1,
        Box::new([
            root::Write::Erase(root::Key::Forge(domain::Key::Forge(1))),
            root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::ForgeNumber { last: 0 }) }),
            root::Write::Save(root::Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
                project: 0,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            }))),
        ]),
    );
    assert!(store.host.above.pop().is_some());
    let mut service = crate::Service::engine(settings, &fixtures::seeds(), None, List::with_capacity(0)).unwrap();
    service.engine.as_mut().unwrap().store = store;
    restore_local(&mut service);
    fixtures::discard_drafter_notes(service.notes());
    assert!(service.engine.as_ref().unwrap().domain.forges().rows.is_empty());
    let link = service.links().pop().unwrap();
    let engine = service.engine.as_mut().unwrap();
    let body = fixtures::http::link_body(&link);
    let mut peer = fixtures::http::Peer::new(engine, b"POST", b"/jig/v1/sign-in/link", &body, None);
    peer.pump(engine, true);
    let j::SignInAnswer::SignedIn(answer) = peer.sign_in_answer(engine) else { panic!("owner sign in") };
    (service, fixtures::http::bearer(answer.token.as_ref().unwrap().expose()))
}
fn making(new: bool) -> w::Making {
    if !new {
        return w::Making::Kept(w::Kept { forge: 1 });
    }
    let place = w::ManagedForge {
        host: b"127.0.0.1".as_slice().into(),
        port: 9,
        tls: None,
        git: b"http://127.0.0.1:9".as_slice().into(),
        web: None,
        git_program: None,
    };
    w::Making::New(w::NewForge { forge: w::ForgeAsk::Connected(place) })
}
pub(super) fn http_connect(service: &mut crate::Service, bearer: &[u8], key: u8, new: bool, bundle: Secret) {
    let request =
        w::Request::Connect(w::Connect { forge: making(new), how: w::How::ForgejoTokens(w::ForgejoTokens {}) });
    fixtures::forge_connecting(service, bearer, key, request, bundle);
}

#[test]
fn a_new_connect_past_the_setup_run_bound_names_the_limit() {
    let mut settings = empty_settings();
    settings.limits.setup.runs = 1;
    let (mut service, bearer) = owner_with(settings);
    let tokens = Tokens::new(1);
    http_connect(&mut service, &bearer, 3, true, tokens.bundle(false));
    assert_eq!(service.engine.as_ref().unwrap().setup.core.runs().len(), 1, "the first Check is still in flight");
    let request =
        w::Request::Connect(w::Connect { forge: making(true), how: w::How::ForgejoTokens(w::ForgejoTokens {}) });
    let answer = fixtures::carried_forge_answer(&mut service, &bearer, 4, request, tokens.bundle(false));
    let full = w::ForgeFull { table: w::ForgeTable::SetupRuns, figure: 1 };
    assert_eq!(answer, w::Outcome::ConnectRefused(w::ConnectRefused { why: w::ForgeRefusal::Full(full) }));
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.setup.core.runs().len(), 1, "the refused request starts no run");
    assert_eq!(engine.domain.forge_connection(2), domain::Connection::NotConnected);
    assert_eq!(engine.domain.forges().rows.len(), 2, "routing refuses after the new forge is kept");
}

pub(super) struct Trace {
    pub(super) keeps: List<(Token, u64)>,
    login: bool,
    ended: bool,
    starts: Option<u32>,
    erase: bool,
}
impl Trace {
    pub(super) fn new() -> Self {
        Self { keeps: List::with_capacity(8), login: false, ended: false, starts: None, erase: false }
    }
    pub(super) fn scan(&mut self, engine: &crate::engine::Engine, tokens: &Tokens) {
        tokens.scan(engine);
        if self.starts.is_none() {
            self.starts = Some(engine.forge.starts.len());
        }
        if !engine.setup.erases.is_empty() {
            assert_eq!(engine.forge.starts.len(), self.starts.unwrap(), "Connect waits for Erased");
            assert_eq!(engine.workers.forges.bot_login(1), Some(b"checked-user".as_slice()));
            self.erase = true;
        }
        assert!(engine.setup.writes.len() <= 1, "keeps are serialized");
        for (owner, write) in &engine.setup.writes {
            if !self.keeps.iter().any(|(seen, _)| seen == owner) {
                if let Some((previous, number)) = self.keeps.iter().last() {
                    assert!(!engine.setup.writes.contains_key(previous));
                    assert!(engine.forge_records.rows.forge(1).unwrap().has(item(*number)));
                }
                self.keeps.push((*owner, write.number)).unwrap();
            }
        }
        for event in &engine.events {
            if let root::Event::Forge(event) = event {
                match event.as_ref() {
                    domain::Event::BotLogin { login, .. } => {
                        assert_eq!(login.as_ref(), b"checked-user");
                        self.login = true;
                    }
                    domain::Event::ConnectEnded { connected: true, .. } => {
                        assert!(self.login);
                        self.ended = true;
                    }
                    _ => {}
                }
            }
        }
        if !engine.forge.starts.is_empty() {
            assert!(engine.store.erases > 0, "Connect follows the carried erase");
            assert!(engine.values.identities.newest(1).is_some(), "identity precedes Connect");
        }
    }
}
fn item(number: u64) -> Item {
    match u16::try_from(number & 0xffff).unwrap() {
        2 => Item::ApiToken,
        3 => Item::GitToken,
        4 => Item::User,
        5 => Item::WebhookSecret,
        10 => Item::Origin,
        _ => panic!("unexpected Check write"),
    }
}
fn turn(service: &mut crate::Service, forge: &mut Forge, tokens: &Tokens, trace: &mut Trace, tick: u64) {
    let engine = service.engine.as_mut().unwrap();
    trace.scan(engine, tokens);
    while engine.notes.pop().is_some() {}
    while engine.setup.answers.pop().is_some() {}
    engine.env.now = Time::from_nanos(tick.checked_mul(1_000_000).unwrap());
    advance(engine);
    trace.scan(engine, tokens);
    engine.forge.iterate(engine.env.now, Wall::EPOCH);
    forge.turn_io(engine);
    forge.turn_server(engine);
    for _ in 0_u32..4 {
        trace.scan(engine, tokens);
        crate::engine::answer(engine);
        trace.scan(engine, tokens);
        // Keep the next completion across one service pass so every durable boundary is observed.
        let mut held = core::mem::replace(&mut engine.store.host.above, Queue::with_capacity(64));
        crate::engine::iterate(engine, engine.env.now, Wall::EPOCH);
        trace.scan(engine, tokens);
        while let Some(event) = held.pop() {
            engine.store.host.above.push(event);
        }
    }
    forge.service.reclaim();
}
fn is_connected(state: domain::Connection) -> bool {
    match state {
        domain::Connection::Connected { .. } => true,
        _ => false,
    }
}
pub(super) fn settle(service: &mut crate::Service, forge: &mut Forge, tokens: &Tokens, connected: bool) -> Trace {
    let mut trace = Trace::new();
    for tick in 1..20_000 {
        turn(service, forge, tokens, &mut trace, tick);
        let engine = service.engine.as_ref().unwrap();
        if engine.setup.no_callers() && engine.setup.core.runs().is_empty() && engine.store.erases > 0 {
            if connected {
                if !is_connected(engine.domain.forge_connection(1)) {
                    continue;
                }
            } else if engine.domain.forges().rows[0].ended.is_none() {
                continue;
            }
            return trace;
        }
    }
    panic!("tokens connect did not settle");
}
pub(super) fn erased(service: &mut crate::Service) {
    let engine = service.engine.as_mut().unwrap();
    assert!(match engine
        .store
        .secrets(Token::new(902), Secrets::Get { owner: SecretOwner::Application, number: records::CARRIED },)
    {
        Some(StoreEvent::Secret { value: None, .. }) => true,
        _ => false,
    });
    let Some(StoreEvent::SecretsLoaded { rows, .. }) = engine.store.secrets(
        Token::new(903),
        Secrets::Load { owner: SecretOwner::Application, after: Some(records::CARRIED.checked_sub(1).unwrap()) },
    ) else {
        panic!("carried rows")
    };
    assert!(rows.is_empty(), "every carried row was erased");
}
fn record(service: &mut crate::Service) -> domain::ForgeRecord {
    fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge)
        .into_iter()
        .find_map(|row| match row {
            root::Record::Forge { row } => match *row {
                domain::Stored::Forge(record) => Some(record),
                _ => None,
            },
            root::Record::Core(_) => None,
        })
        .unwrap()
}
/// One service pass with the plans played by the test and no forge on the wire: the forge component's io is
/// dropped, and its `Connected` given by the test.
fn quiet_turn(service: &mut crate::Service, tokens: &Tokens, trace: &mut Trace, tick: u64) {
    let engine = service.engine.as_mut().unwrap();
    let seen = |engine: &crate::engine::Engine, trace: &mut Trace| {
        trace.scan(engine, tokens);
    };
    seen(engine, trace);
    while engine.notes.pop().is_some() {}
    while engine.setup.answers.pop().is_some() {}
    engine.env.now = Time::from_nanos(tick.checked_mul(1_000_000).unwrap());
    advance(engine);
    seen(engine, trace);
    engine.forge.iterate(engine.env.now, Wall::EPOCH);
    while engine.forge.io.pop().is_some() {}
    for _ in 0_u32..4 {
        seen(engine, trace);
        crate::engine::answer(engine);
        seen(engine, trace);
        // Keep the next completion across one service pass so every durable boundary is observed.
        let mut held = core::mem::replace(&mut engine.store.host.above, Queue::with_capacity(64));
        crate::engine::iterate(engine, engine.env.now, Wall::EPOCH);
        seen(engine, trace);
        while let Some(event) = held.pop() {
            engine.store.host.above.push(event);
        }
    }
}
/// The test's side of the plans and the forge component, with the service's clock.
pub(super) struct Played {
    pub(super) trace: Trace,
    tick: u64,
}
impl Played {
    pub(super) fn new() -> Self {
        Self { trace: Trace::new(), tick: 1 }
    }
    fn turn(&mut self, service: &mut crate::Service, tokens: &Tokens) {
        quiet_turn(service, tokens, &mut self.trace, self.tick);
        self.tick = self.tick.checked_add(1).unwrap();
    }
    /// The next run the layer starts, or the next answer it gives a run.
    pub(super) fn next(&mut self, service: &mut crate::Service, tokens: &Tokens) -> host::Request {
        for _ in 0_u32..2_000 {
            let script = service.engine.as_mut().unwrap().setup.script.as_mut().expect("scripted plans");
            while let Some(request) = script.pop() {
                match request {
                    host::Request::Run { .. } | host::Request::Answer { .. } => return request,
                    host::Request::Add(_)
                    | host::Request::Remove { .. }
                    | host::Request::Close
                    | host::Request::Abort => {}
                }
            }
            self.turn(service, tokens);
        }
        panic!("the layer asks the plans");
    }
    /// Gives the run one event of its plan, and takes the layer's answer to it.
    fn give(&mut self, service: &mut crate::Service, tokens: &Tokens, event: host::Event) -> host::Answer {
        service.engine.as_mut().unwrap().setup.above.push(event);
        let host::Request::Answer { answer, .. } = self.next(service, tokens) else { panic!("the layer's answer") };
        answer
    }
    /// Plays a token check of `forge.md`'s `Check`: the layer must give it the carried tokens, and keeps no user yet.
    fn check(&mut self, service: &mut crate::Service, tokens: &Tokens, user: u64) {
        use skein_forge_setup::item::Item as I;
        let host::Request::Run { run, plan: host::Plan::Check { forge: 1 } } = self.next(service, tokens) else {
            panic!("a token check")
        };
        for (item, value) in [(I::ApiToken, &tokens.api), (I::GitToken, &tokens.git)] {
            let host::Answer::Read(Some(read)) =
                self.give(service, tokens, host::Event::Need { run, need: host::Need::Read(item) })
            else {
                panic!("the carried {item:?}")
            };
            assert!(read.expose() == value.expose(), "the carried {item:?}");
        }
        let kept_user = self.give(service, tokens, host::Event::Need { run, need: host::Need::Read(I::User) });
        assert_eq!(kept_user, host::Answer::Read(None));
        let bytes = Secret::new(Box::from(user.to_le_bytes()));
        let written =
            self.give(service, tokens, host::Event::Need { run, need: host::Need::Write { item: I::User, bytes } });
        assert_eq!(written, host::Answer::Written);
        let outcome = reconcile::Outcome::Identity { id: user, login: b"checked-user".as_slice().into() };
        service.engine.as_mut().unwrap().setup.above.push(host::Event::Done { run, outcome });
    }
    /// Settles until the forge component is given an access, then says it connected, and settles that.
    pub(super) fn connect(&mut self, service: &mut crate::Service, tokens: &Tokens) {
        let before = service.engine.as_ref().unwrap().forge.starts.len();
        for _ in 0_u32..2_000 {
            self.turn(service, tokens);
            if service.engine.as_ref().unwrap().forge.starts.len() > before {
                service
                    .engine
                    .as_mut()
                    .unwrap()
                    .forge
                    .above
                    .push(skein_forge_connection::Event::Connected { forge: 1 });
                return self.until(service, tokens, true);
            }
        }
        panic!("the checked forge is started");
    }
    /// Settles the layer's work: until the forge connects, or else until its row ends.
    pub(super) fn until(&mut self, service: &mut crate::Service, tokens: &Tokens, connected: bool) {
        for _ in 0_u32..2_000 {
            self.turn(service, tokens);
            let engine = service.engine.as_ref().unwrap();
            if engine.setup.no_callers() && engine.setup.core.runs().is_empty() && engine.store.erases > 0 {
                if connected {
                    if is_connected(engine.domain.forge_connection(1)) {
                        return;
                    }
                } else if engine.domain.forges().rows[0].ended.is_some() {
                    return;
                }
            }
        }
        panic!("the tokens connect settles");
    }
}
#[test]
fn malformed_wire_bundles_erase_without_staging_a_plan() {
    for codes in [&[2_u16][..], &[1_u16, 2, 3][..]] {
        let tokens = Tokens::new(61);
        let mut items = List::with_capacity(3);
        for code in codes {
            items.push((*code, tokens.api.expose())).unwrap();
        }
        let bundle = records::encode_pasted(items.as_slice()).unwrap();
        let (mut service, bearer) = owner();
        http_connect(&mut service, &bearer, 1, true, bundle);
        let mut forge = Forge::new(false);
        let trace = settle(&mut service, &mut forge, &tokens, false);
        assert!(trace.keeps.is_empty());
        let engine = service.engine.as_ref().unwrap();
        assert!(engine.setup.staged.is_empty() && engine.setup.core.runs().is_empty());
        assert!(engine.setup.io.is_empty());
        assert!(engine.forge_records.rows.forge(1).is_none());
        assert_eq!(
            engine.domain.forges().rows[0].ended.as_deref(),
            Some(b"the pasted values are not a Forgejo's tokens".as_slice())
        );
        erased(&mut service);
    }
}

#[test]
fn changed_digest_and_other_bundle_version_stop_before_any_plan() {
    let tokens = Tokens::new(71);
    let mut other_version: Box<[u8]> = Box::from(tokens.bundle(false).expose());
    other_version[..2].copy_from_slice(&2_u16.to_be_bytes());
    for (value, changed, words) in [
        (tokens.bundle(false), true, b"the pasted value changed".as_slice()),
        (Secret::new(other_version), false, records::PastedError::Version.message()),
        (Secret::new(Box::from([0_u8])), false, b"the pasted values are not a Forgejo's tokens".as_slice()),
    ] {
        let mut service = routing_service(4, Duration::from_secs(60));
        let engine = service.engine.as_mut().unwrap();
        let mut digest = skein_lib::sha256::digest(value.expose());
        if changed {
            digest[0] ^= 1;
        }
        engine.store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, value));
        assert!(engine.store.host.above.pop().is_some());
        public::tokens_connect(
            engine,
            1,
            Token::new(90),
            jig_domain_core::Carried { number: records::CARRIED, digest },
        );
        assert!(engine.setup.no_callers() && engine.setup.core.runs().is_empty() && engine.setup.staged.is_empty());
        assert!(engine.setup.writes.is_empty());
        assert!(engine.events.iter().any(|event| match event {
            root::Event::Forge(event) => match event.as_ref() {
                domain::Event::ConnectEnded { connected: false, why: Some(why), stop: None, .. } =>
                    why.as_ref() == words,
                _ => false,
            },
            _ => false,
        }));
    }
}

#[test]
fn a_login_rewrite_preserves_the_endpoint_but_an_author_change_replaces_it() {
    let tokens = Tokens::new(81);
    let (mut service, bearer) = owner();
    service.engine.as_mut().unwrap().setup.script = Some(Queue::uncapped());
    http_connect(&mut service, &bearer, 1, true, tokens.bundle(false));
    let mut played = Played::new();
    played.check(&mut service, &tokens, 42);
    played.connect(&mut service, &tokens);
    let mut kept = record(&mut service);
    kept.bot.login = b"renamed-user".as_slice().into();
    let engine = service.engine.as_mut().unwrap();
    crate::forges::record(engine, kept.clone());
    assert_eq!(engine.workers.forges.bot_login(1), Some(b"renamed-user".as_slice()));
    assert_eq!(engine.forge.starts.len(), 1);
    assert_eq!(engine.values.identities.newest(1).unwrap().0, 1);
    kept.bot.name = b"New author".as_slice().into();
    crate::forges::record(engine, kept);
    assert_eq!(engine.forge.starts.len(), 2);
    assert_eq!(engine.values.identities.newest(1).unwrap().0, 2);
    tokens.scan(engine);
}
