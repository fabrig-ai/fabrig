//! Both browser and forge talk HTTP; the issuer signs with the world's own fixture key.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests construct and inspect HTTP fixtures"
)]
use super::{fixtures, sign_in::oauth_limits};
use crate::{clients::Clients, engine::Engine};
use skein_fake_oauth as fake;
use skein_io as io;
use skein_lib::{Duration, List, Queue, Secret, Time, Token, Wall, bytes};
use skein_oauth as oauth;
use skein_world::stream::Wire;
use temper_engine_domain as root;
use temper_engine_domain_forge::{self as forge, LinkEvidence, LinkStart};

const FORGE: u16 = 1;
const PERSON: u64 = 81;
const USER: u64 = 42;
const API: &[u8] = b"http://127.0.0.1:3000";
const API_HOST: &str = "127.0.0.1:3000";
const PUBLIC: &str = "temper.example";
const WEB: &[u8] = b"https://git.example";
const ISSUER: &[u8] = b"https://git.example/";
const AUTHORIZE: &[u8] = b"https://git.example/login/oauth/authorize";
const REDIRECT: &[u8] = b"https://temper.example/forges/1/link";
const DISCOVERY: &str = "/.well-known/openid-configuration";
const KEYS: &str = "/login/oauth/keys";
const EXCHANGE: &str = "/login/oauth/access_token";
const CLIENT: &[u8] = b"abc";
const LOGIN: &[u8] = b"ada<&>";
const ANSWER: Token = Token::new(63);
const BROWSER: Token = Token::new(9902);
const OUTBOUND: Token = Token::new(9903);
const LIFE: Duration = Duration::from_secs(120);
const START: Time = Time::from_nanos(1);
const WALL: Wall = Wall::from_nanos(10_000_000_000);
const UNKNOWN: &[u8] = b"This link can't continue";
const FAILURE: &[u8] = b"temper couldn't read who you are on git.example";

struct Outgoing {
    owner: Token,
    wire: Wire,
    answered: bool,
}

struct World {
    service: crate::Service,
    now: Time,
    issuer: fake::Issuer,
    requests: List<&'static str>,
}

impl World {
    fn new(states: u32, fault: Option<fake::Fault>) -> Self {
        Self::with_service(fixtures::ready(), states, fault)
    }

    fn with_service(mut service: crate::Service, states: u32, fault: Option<fake::Fault>) -> Self {
        let mut config = fixtures::engine();
        config.clients.public = crate::startup::application::Origin::parse(b"https://temper.example");
        config.limits.setup.states = states;
        config.limits.setup.state_life = LIFE;
        let engine = service.engine.as_mut().unwrap();
        *engine.clients = Clients::new(
            &jig_protocol_config::Directories::working(),
            &config.jig,
            &config.clients,
            &fixtures::seeds(),
            &config.limits,
            None,
            None,
            &[],
        )
        .unwrap();
        engine.clients.starting = None;
        engine.setup.resolved(crate::ForgeRuntime {
            number: FORGE,
            address: API_HOST.parse().unwrap(),
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
            log_origins: List::with_capacity(0),
        });
        fixtures::listening(&mut service);
        let mut issuer = fake::Issuer::new(
            fake::Config {
                authorization_url: AUTHORIZE.into(),
                token_endpoint: endpoint(EXCHANGE),
                client_id: CLIENT.into(),
                client_secret: None,
                redirect_uri: REDIRECT.into(),
                refresh_token: Secret::new(b"fixture-refresh".as_slice().into()),
                terms: Some(fake::Terms {
                    issued: Box::new([]),
                    omit_issued: false,
                    revocation_endpoint: None,
                    varying_port: false,
                    openid: Some(fake::OpenId {
                        issuer: ISSUER.into(),
                        key_set_url: endpoint(KEYS),
                        subject: b"42".as_slice().into(),
                        lifetime: Duration::from_secs(3600),
                        header_kid: true,
                        fault,
                    }),
                }),
            },
            fake::Limits {
                document: oauth_limits(),
                uri_bytes: 2048,
                request_bytes: 16_384,
                codes: 4,
                rotations: 4,
                plans: 4,
                carried: 4,
            },
        )
        .unwrap();
        issuer
            .sign_in_with_username(
                fake::Account {
                    subject: b"42".as_slice().into(),
                    email: None,
                    name: Some(b"not the login".as_slice().into()),
                },
                LOGIN.into(),
            )
            .unwrap();
        Self { service, now: START, issuer, requests: List::with_capacity(12) }
    }

    fn engine(&mut self) -> &mut Engine {
        self.service.engine.as_mut().unwrap()
    }

    fn start(&mut self, web: Option<&[u8]>) -> LinkStart {
        let now = self.now;
        let engine = self.engine();
        crate::engine::clock(engine, now, WALL);
        crate::route::request(
            engine,
            root::Request::LinkStart {
                forge: FORGE,
                person: PERSON,
                request: ANSWER,
                client: CLIENT.into(),
                place: forge::Place {
                    api: forge::Address { host: b"127.0.0.1".as_slice().into(), port: 3000, tls: None },
                    web: web.map(Box::from),
                    git: WEB.into(),
                },
            },
        );
        let Some(root::Event::Forge(event)) = engine.events.pop() else { panic!("link start terminal") };
        let forge::Event::LinkStarted { forge: FORGE, request: ANSWER, answer } = *event else {
            panic!("unrelated terminal")
        };
        assert!(engine.events.is_empty());
        answer
    }

    fn address(&mut self) -> Box<[u8]> {
        let LinkStart::Address(address) = self.start(Some(WEB)) else { panic!("start admitted") };
        address
    }

    fn finish(&mut self, number: u16, person: u64, code: &[u8]) -> LinkEvidence {
        let now = self.now;
        let engine = self.engine();
        crate::engine::clock(engine, now, WALL);
        crate::route::request(
            engine,
            root::Request::LinkFinish { forge: number, person, request: ANSWER, code: code.into() },
        );
        let Some(root::Event::Forge(event)) = engine.events.pop() else { panic!("link finish terminal") };
        let forge::Event::LinkFinished { forge, request: ANSWER, answer } = *event else {
            panic!("unrelated terminal")
        };
        assert_eq!(forge, number);
        assert!(engine.events.is_empty());
        answer
    }

    fn authorize(&mut self, address: Box<[u8]>, refused: bool) -> Box<str> {
        let mut out = Queue::uncapped();
        self.issuer.step(fake::Event::Authorize { url: Secret::new(address), now: self.now }, &mut out);
        let Some(fake::Request::Redirect { state, code, .. }) = out.pop() else {
            panic!("forge authorizes the exact public registration")
        };
        self.issuer.queue(plan(refused)).unwrap();
        format!("/forges/{FORGE}/link?code={}&state={}", text(code.expose()), text(state.expose())).into_boxed_str()
    }

    fn checked_return(&mut self) -> Box<[u8]> {
        let address = self.address();
        let target = self.authorize(address, false);
        let page = self.visit(&target);
        ending(&page, b"One step left");
        printed_code(&page).into()
    }

    fn visit(&mut self, target: &str) -> Box<[u8]> {
        self.call("GET", PUBLIC, target)
    }

    fn call(&mut self, method: &str, host: &str, target: &str) -> Box<[u8]> {
        let mut browser = Wire::new(7).fragments_up_to(192);
        browser.write(format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes());
        let now = self.now;
        self.engine().clients.clock(now, WALL);
        assert!(self.engine().clients.up(io::Event::Accepted {
            owner: Token::new(crate::tokens::SERVER),
            socket: BROWSER,
            peer: fixtures::http::address(),
        }));
        let mut browser_owner = None;
        let mut outbound = None;
        let mut settled = false;
        for _ in 0_u32..512 {
            let now = self.now;
            let engine = self.engine();
            engine.clients.iterate(now, WALL, &mut engine.events, &engine.workers.forges, None, &mut engine.accounts);
            while let Some(request) = self.engine().clients.io.pop() {
                match request {
                    io::Request::Bind { socket: BROWSER, owner } => browser_owner = Some(owner),
                    io::Request::Connect { owner, addr } => {
                        assert!(outbound.is_none(), "one outbound connection per return");
                        assert_eq!(
                            addr,
                            io::Addr::Ip(API_HOST.parse().unwrap()),
                            "read from the pinned API, never the web host"
                        );
                        self.up(io::Event::Connecting { owner, socket: OUTBOUND });
                        self.up(io::Event::Connected { owner });
                        outbound = Some(Outgoing { owner, wire: Wire::new(11).fragments_up_to(192), answered: false });
                    }
                    io::Request::Stream { stream: BROWSER, down } => browser.take(down),
                    io::Request::Stream { stream: OUTBOUND, down } => outbound.as_mut().unwrap().wire.take(down),
                    io::Request::Close { entity: OUTBOUND } => {
                        self.up(io::Event::Closed { owner: outbound.take().unwrap().owner });
                    }
                    io::Request::Close { entity: BROWSER } | io::Request::CloseAfterFlush { entity: BROWSER } => {
                        self.up(io::Event::Closed { owner: browser_owner.take().unwrap() });
                        settled = true;
                    }
                    other @ (io::Request::Listen { .. }
                    | io::Request::Bind { .. }
                    | io::Request::Reject { .. }
                    | io::Request::Stream { .. }
                    | io::Request::Output { .. }
                    | io::Request::Spawn { .. }
                    | io::Request::SpawnAlone { .. }
                    | io::Request::Signal { .. }
                    | io::Request::Usage { .. }
                    | io::Request::Window { .. }
                    | io::Request::Close { .. }
                    | io::Request::CloseAfterFlush { .. }
                    | io::Request::Abort { .. }) => panic!("unexpected I/O {other:?}"),
                }
            }
            if let Some(outbound) = &mut outbound {
                if !outbound.answered
                    && let Some(response) = self.respond(&outbound.wire.received)
                {
                    outbound.wire.write(&response);
                    outbound.answered = true;
                }
                if let Some(up) = outbound.wire.answer() {
                    self.up(io::Event::Stream { owner: outbound.owner, up });
                }
            }
            if let Some(owner) = browser_owner
                && let Some(up) = browser.answer()
            {
                self.up(io::Event::Stream { owner, up });
            }
            if settled {
                assert!(outbound.is_none(), "outbound closes before the browser answer");
                assert!(self.engine().events.is_empty(), "a browser return does not apply a link");
                return browser.received.as_slice().into();
            }
        }
        panic!("the scripted return settles");
    }

    fn up(&mut self, event: io::Event) {
        assert!(self.engine().clients.up(event));
    }

    fn respond(&mut self, request: &[u8]) -> Option<Box<[u8]>> {
        let end = bytes::find(request, b"\r\n\r\n")?;
        let headers = text(request.get(..end)?);
        let body = request.get(end.checked_add(4)?..)?;
        let mut header = headers.split("\r\n");
        let target = header.next()?;
        let mut length = 0;
        let mut host = None;
        for line in header {
            let (key, val) = line.split_once(": ")?;
            if key.eq_ignore_ascii_case("Content-Length") {
                length = val.parse().unwrap();
            }
            if key.eq_ignore_ascii_case("Host") {
                host = Some(val);
            }
        }
        assert_eq!(host, Some(API_HOST));
        if body.len() < length {
            return None;
        }
        assert_eq!(body.len(), length);
        let event = if target == format!("GET {DISCOVERY} HTTP/1.1") {
            self.requests.push(DISCOVERY).unwrap();
            return Some(response(200, br#"{"issuer":"https://git.example/","jwks_uri":"https://elsewhere.invalid/keys","token_endpoint":"https://elsewhere.invalid/token"}"#));
        } else if target == format!("GET {KEYS} HTTP/1.1") {
            self.requests.push(KEYS).unwrap();
            fake::Event::Get { id: 1, endpoint: endpoint(KEYS), now: self.now, wall: WALL }
        } else {
            assert_eq!(target, format!("POST {EXCHANGE} HTTP/1.1"));
            self.requests.push(EXCHANGE).unwrap();
            assert!(!text(body).contains("client_secret"));
            assert!(headers.contains("application/x-www-form-urlencoded"));
            fake::Event::Post {
                request: oauth::HttpRequest {
                    id: 1,
                    method: oauth::Method::Post,
                    endpoint: endpoint(EXCHANGE),
                    content_type: b"application/x-www-form-urlencoded",
                    body: body.into(),
                    deadline: self.now.saturating_add(LIFE),
                },
                now: self.now,
                wall: WALL,
            }
        };
        let mut out = Queue::uncapped();
        self.issuer.step(event, &mut out);
        let Some(fake::Request::Http(answer)) = out.pop() else { panic!("API peer answered") };
        Some(response(answer.status, &answer.body))
    }
}

fn text(value: &[u8]) -> &str {
    core::str::from_utf8(value).unwrap()
}

fn endpoint(path: &str) -> Box<[u8]> {
    format!("{}{path}", text(API)).into_bytes().into_boxed_slice()
}

fn response(status: u16, body: &[u8]) -> Box<[u8]> {
    format!("HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), text(body)).into_bytes().into_boxed_slice()
}

fn plan(refused: bool) -> fake::Plan {
    let body = if refused {
        fake::Body::Raw(Secret::new(br#"{"error":"private-forge-diagnostic"}"#.as_slice().into()))
    } else {
        fake::Body::Token(oauth::TokenResponse {
            access_token: Secret::new(b"fixture-access".as_slice().into()),
            refresh_token: None,
            expires_in: 3600,
            scope: Some(b"openid profile".as_slice().into()),
            id_token: None,
            earliest_refresh_at: None,
        })
    };
    fake::Plan { status: if refused { 400 } else { 200 }, body, delay: Duration::ZERO, retry_after: Duration::ZERO }
}

fn ending(page: &[u8], words: &[u8]) {
    assert!(page.starts_with(b"HTTP/1.1 200 "), "expected a 200 return page");
    assert!(bytes::find(page, words).is_some(), "missing {}", text(words));
    let headers = text(page).split_once("\r\n\r\n").unwrap().0.to_ascii_lowercase();
    assert!(headers.contains("cache-control: no-store"));
    assert!(headers.contains("referrer-policy: no-referrer"));
    assert!(!headers.contains("set-cookie") && !headers.contains("location"));
    assert!(bytes::find(page, b"fixture-access").is_none());
}

fn state(address: &[u8]) -> &str {
    text(address).split_once("&state=").unwrap().1.split('&').next().unwrap()
}

fn printed_code(page: &[u8]) -> &[u8] {
    let bytes = text(page).split_once("<code>forge link 1 ").unwrap().1.split_once("</code>").unwrap().0.as_bytes();
    assert_eq!(bytes.len(), 11);
    assert_eq!(bytes.get(5), Some(&b'-'));
    for byte in bytes.iter().take(5).chain(bytes.iter().skip(6)) {
        assert!(b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(byte));
    }
    bytes
}

#[test]
fn the_start_names_the_browser_place_and_public_return_within_its_own_bound() {
    let mut world = World::new(1, None);
    assert_eq!(world.start(None), LinkStart::NoWeb);
    let address = world.address();
    assert!(address.starts_with(b"https://git.example/login/oauth/authorize?client_id=abc&redirect_uri=https%3A%2F%2Ftemper.example%2Fforges%2F1%2Flink&response_type=code&scope=openid%20profile&state="));
    assert!(address.len() <= 2048);
    let (_, tail) = text(&address).split_once("&code_challenge=").unwrap();
    let (challenge, nonce) = tail.split_once("&code_challenge_method=S256&nonce=").unwrap();
    assert_eq!((state(&address).len(), challenge.len(), nonce.len()), (43, 43, 43));
    assert_ne!(state(&address), nonce);
    assert_eq!(world.start(Some(WEB)), LinkStart::Busy);
    assert!(world.requests.is_empty());
    world.now = START.saturating_add(LIFE);
    assert_ne!(world.address(), address);
}

#[test]
fn the_return_reads_three_pinned_api_paths_and_finishes_once_for_its_starter() {
    let mut world = World::new(1, None);
    let address = world.address();
    let target = world.authorize(address, false);
    let page = world.visit(&target);
    ending(&page, b"One step left");
    ending(&page, b"git.example says you're <strong>ada&lt;&amp;&gt;</strong>");
    ending(&page, b"within 2 minutes");
    ending(&page, b"Nothing was linked yet");
    ending(&page, b"It works for whoever started this link alone.");
    assert_eq!(world.requests.as_slice(), &[DISCOVERY, KEYS, EXCHANGE]);
    ending(&world.visit(&target), UNKNOWN);
    assert_eq!(world.requests.len(), 3, "a repeat sends nothing");

    let code = printed_code(&page);
    assert_eq!(world.finish(FORGE, PERSON + 1, code), LinkEvidence::Unknown);
    assert_eq!(world.finish(FORGE + 1, PERSON, code), LinkEvidence::Unknown);
    assert_eq!(world.finish(FORGE, PERSON, b"AAAAAAAAAAA"), LinkEvidence::Unknown);
    assert_eq!(world.finish(FORGE, PERSON, &code.to_ascii_lowercase()), user());
    assert_eq!(world.finish(FORGE, PERSON, code), LinkEvidence::Unknown);
    for supplied in [0_u8, 1, 2] {
        let code = world.checked_return();
        let sent = match supplied {
            0 => code,
            1 => code.iter().copied().filter(|byte| *byte != b'-').collect(),
            _ => code.iter().copied().filter(|byte| *byte != b'-').map(|byte| byte.to_ascii_lowercase()).collect(),
        };
        assert_eq!(world.finish(FORGE, PERSON, &sent), user());
    }
}

fn user() -> LinkEvidence {
    LinkEvidence::User { person: PERSON, user: USER, login: LOGIN.into() }
}

#[test]
fn an_unknown_malformed_or_expired_state_does_not_trade_a_code_but_a_denial_spends_its_start() {
    let mut world = World::new(1, None);
    let address = world.address();
    let state = state(&address);
    ending(&world.visit("/forges/1/link?code=unused&state=unrelated"), UNKNOWN);
    ending(&world.visit(&format!("/forges/3/link?error=access_denied&state={state}")), UNKNOWN);
    ending(&world.visit(&format!("/forges/1/link?error=access_denied&state={state}&state={state}")), UNKNOWN);
    let denied = format!("/forges/1/link?error=access_denied&state={state}");
    assert!(world.call("POST", PUBLIC, &denied).starts_with(b"HTTP/1.1 405"));
    assert!(world.call("GET", "127.0.0.1:7100", &denied).starts_with(b"HTTP/1.1 404"));
    let page = world.visit(&denied);
    ending(&page, b"git.example didn't authorize temper");
    ending(&page, b"access_denied");
    ending(&world.visit(&denied), UNKNOWN);
    let address = world.address();
    let target = world.authorize(address, false);
    world.now = START.saturating_add(LIFE);
    ending(&world.visit(&target), UNKNOWN);
    assert!(world.requests.is_empty());
}

#[test]
fn invalid_forge_tokens_and_exchanges_give_only_a_bounded_reason_page() {
    for (fault, refused, reason) in [
        (Some(fake::Fault::AnotherKey), false, b"RS256 signature".as_slice()),
        (Some(fake::Fault::AlgHs256), false, b"RS256 signature"),
        (Some(fake::Fault::Issuer), false, b"expected issuer"),
        (Some(fake::Fault::Audience), false, b"as its audience"),
        (Some(fake::Fault::Nonce), false, b"match the start's nonce"),
        (Some(fake::Fault::Expired(Duration::from_secs(1))), false, b"ID token expired"),
        (None, true, b"refused the authorization code"),
    ] {
        let mut world = World::new(1, fault);
        let address = world.address();
        let target = world.authorize(address, refused);
        let page = world.visit(&target);
        ending(&page, FAILURE);
        ending(&page, reason);
        assert!(bytes::find(&page, b"One step left").is_none());
        assert!(bytes::find(&page, b"forge link 1 ").is_none());
        assert!(bytes::find(&page, b"private-forge-diagnostic").is_none());
        ending(&world.visit(&target), UNKNOWN);
    }
}

#[test]
fn codes_have_their_own_capacity_and_lifetime_and_neither_table_survives_restart() {
    let mut world = World::new(1, None);
    let code = world.checked_return();
    let address = world.address();
    let target = world.authorize(address, false);
    ending(&world.visit(&target), b"couldn't hold a finishing code");
    ending(&world.visit(&target), UNKNOWN);
    world.now = START.saturating_add(LIFE);
    assert_eq!(world.finish(FORGE, PERSON, &code), LinkEvidence::Unknown);
    let code = world.checked_return();
    let start = world.address();
    let mut restarted = World::new(1, None);
    restarted.now = world.now;
    ending(&restarted.visit(&format!("/forges/1/link?code=unused&state={}", state(&start))), UNKNOWN);
    assert_eq!(restarted.finish(FORGE, PERSON, &code), LinkEvidence::Unknown);
    assert!(restarted.requests.is_empty());
}

#[test]
fn the_wire_link_through_forgejo_makes_the_owner_eligible_to_approve() {
    use crate::setup::tests::{create_tests, lifecycle_tests::github_tests};
    use jig_domain_people::{ApplicationScope, Outcome, ProposalChoice, Reply};
    use temper_client_protocol_wire::v1 as w;

    let (mut forgejo, mut service) = create_tests::set_up_owner();
    create_tests::adopt_first(&mut forgejo, &mut service);
    let engine = service.engine.as_mut().expect("a ready root");
    let mut record = engine.domain.forge_record(FORGE).expect("kept Forgejo").clone();
    // The person is initially unknown to this forge. Its OAuth endpoints live
    // at the exchange fake's separate API and browser places.
    record.person = None;
    record.place.api = forge::Address { host: b"127.0.0.1".as_slice().into(), port: 3000, tls: None };
    record.place.web = Some(WEB.into());
    engine.step(root::Event::Forge(Box::new(forge::Event::Restore { record: forge::Stored::Forge(record) })));

    let mut world = World::with_service(service, 1, None);
    let kept = github_tests::request(
        &mut world.service,
        51,
        ApplicationScope::Deployment,
        w::Request::LinkClient(w::LinkClient { forge: FORGE, client: Some(CLIENT.into()) }),
    );
    assert_eq!(kept, Some(w::Outcome::LinkClientKept));
    let forge::Signers::NoOwner(_) = world.engine().domain.temper_signers(1, FORGE) else {
        panic!("the owner is not yet known to the forge");
    };
    let Some(w::Outcome::Link(link)) = github_tests::request(
        &mut world.service,
        52,
        ApplicationScope::Own,
        w::Request::LinkAccount(w::LinkAccount { forge: FORGE, code: None }),
    ) else {
        panic!("the wire start gives the browser address")
    };
    let target = world.authorize(link.address, false);
    let page = world.visit(&target);
    let code = printed_code(&page);
    let linked = github_tests::request(
        &mut world.service,
        53,
        ApplicationScope::Own,
        w::Request::LinkAccount(w::LinkAccount { forge: FORGE, code: Some(code.into()) }),
    );
    assert_eq!(
        linked,
        Some(w::Outcome::Linked(w::Linked {
            forge: FORGE,
            user: USER,
            login: LOGIN.into(),
            host: b"git.example".as_slice().into(),
            was: None,
            from: None
        }))
    );

    assert_eq!(world.engine().domain.temper_signers(1, FORGE), &forge::Signers::Owners);
    let proposal = create_tests::pending_approval(&mut world.service, 54, 1, 1);
    let reply = create_tests::accept_approval(&mut world.service, 55, proposal);
    let Reply::Outcome(Outcome::ProposalDecided { choice, .. }) = reply else {
        panic!("the linked owner counts toward the forge's approval rule: {reply:?}");
    };
    assert_eq!(choice, ProposalChoice::Accepted);
}
