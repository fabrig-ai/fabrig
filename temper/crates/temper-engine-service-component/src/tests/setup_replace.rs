#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "routing tests inspect captured events and diagnostics"
)]
//! Replacement access and durable records (temper/docs/design/protocol/forge/engine.md, 2 and 6).
use super::tokens_tests::Tokens;
use super::*;

const FORGE: u16 = 1;
const REQUEST: Token = Token::new(90);

fn carried(service: &mut crate::Service, value: Secret) -> jig_domain_core::Carried {
    let digest = skein_lib::sha256::digest(value.expose());
    let engine = service.engine.as_mut().unwrap();
    engine.store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, value));
    let Some(StoreEvent::Carried { number, .. }) = engine.store.host.above.pop() else { panic!("carried value") };
    jig_domain_core::Carried { number, digest }
}
fn replace(service: &mut crate::Service, value: Secret) -> u64 {
    let carried = carried(service, value);
    let number = carried.number;
    crate::route::request(
        service.engine.as_mut().unwrap(),
        root::Request::Replace { forge: FORGE, request: REQUEST, carried },
    );
    number
}
fn stopped_before_plan(service: &crate::Service, why: &[u8]) {
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.setup.no_callers() && engine.setup.staged.is_empty() && engine.setup.core.runs().is_empty());
    assert!(
        engine.events.iter().any(|event| match event {
            root::Event::Forge(event) => match event.as_ref() {
                domain::Event::ConnectEnded { connected: false, why: Some(found), .. } => found.as_ref() == why,
                _ => false,
            },
            _ => false,
        }),
        "events: {:?}",
        engine.events
    );
}
fn app_bundle() -> (Secret, Secret) {
    let pem = Secret::new(skein_fake_forge_github::keys::pem(skein_fake_forge_github::keys::KEYS[1]).unwrap());
    let bundle = temper_client_domain_forge::forge::forges::pasted_app_key(pem.expose()).unwrap();
    (pem, bundle)
}
fn no_key_in_diagnostics(service: &crate::Service, pem: &Secret) {
    let engine = service.engine.as_ref().unwrap();
    for secret in [pem.expose(), skein_fake_forge_github::keys::KEYS[1]] {
        for event in &engine.events {
            assert!(!contains(alloc::format!("{event:?}").as_bytes(), secret));
        }
        for note in &engine.notes {
            assert!(!contains(alloc::format!("{note:?}").as_bytes(), secret));
        }
        for request in &engine.requests {
            assert!(!contains(alloc::format!("{request:?}").as_bytes(), secret));
        }
    }
}
fn reconcile_app(service: &mut crate::Service) -> Token {
    let mut face = Face::new();
    let mut github = skein_forge_kit::github::Fake::new(7);
    let engine = service.engine.as_mut().unwrap();
    advance(engine);
    let run = *engine.setup.core.runs().first().expect("Connected starts reconcile").0;
    assert_eq!(engine.setup.core.runs().get(&run).unwrap().kind, Kind::Reconcile);
    for _ in 0_u32..16 {
        if service.engine.as_ref().unwrap().setup.core.runs().is_empty() {
            break;
        }
        lifecycle_tests::github_reply(service, &mut face, &mut github);
        crate::engine::iterate(service.engine.as_mut().unwrap(), Time::ZERO, Wall::EPOCH);
    }
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.setup.core.runs().is_empty());
    for _ in 0_u32..8 {
        advance(engine);
        assert!(engine.setup.core.runs().is_empty(), "one reconcile per Connected");
    }
    run
}
fn connected_github() -> (Box<crate::Service>, fixtures::ForgeFace, Token) {
    let store = fixtures::records_store();
    let mut service = Box::new(local_service(github_config(8, Duration::from_secs(3600), None), store));
    load_routing(&mut service);
    restore_local(&mut service);
    lifecycle_tests::app(&mut service);
    lifecycle::connect(service.engine.as_mut().unwrap(), FORGE);
    let mut connection = fixtures::ForgeFace::new();
    connection.connected(&mut service);
    assert!(contains(connection.sent(), b"GET /app/installations"));
    connection.answer(&mut service, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
    let run = reconcile_app(&mut service);
    (service, connection, run)
}
fn finish_paste(service: &mut crate::Service, pem: &Secret, success: bool) -> Option<Box<[u8]>> {
    for _ in 0_u32..32 {
        no_key_in_diagnostics(service, pem);
        let engine = service.engine.as_mut().unwrap();
        crate::engine::answer(engine);
        advance(engine);
        if engine.setup.no_callers() {
            break;
        }
    }
    no_key_in_diagnostics(service, pem);
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.setup.no_callers() && engine.setup.core.runs().is_empty());
    let mut why = None;
    let mut ended = 0_u32;
    while let Some(event) = engine.events.pop() {
        if let root::Event::Forge(event) = event
            && let domain::Event::ConnectEnded { connected, why: reason, .. } = *event
        {
            assert_eq!(connected, success);
            why = reason;
            ended = ended.checked_add(1).unwrap();
        }
    }
    assert_eq!(ended, 1);
    why
}
#[test]
fn another_apps_key_stops_before_writes_and_preserves_connection() {
    let (mut service, _connection, _) = connected_github();
    let (pem, bundle) = app_bundle();
    let before = service.engine.as_ref().unwrap().setup.next_write;
    let number = replace(&mut service, bundle);
    let mut face = Face::new();
    face.sent(&mut service);
    face.reply(&mut service, br#"{"id":8,"slug":"another-app","permissions":{},"events":[]}"#);
    let why = finish_paste(&mut service, &pem, false).unwrap();
    assert!(contains(&why, b"OtherApp"));
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.setup.next_write, before);
    assert!(
        engine.forge_records.rows.forge(FORGE).unwrap().get(Item::AppKey).unwrap()
            == skein_fake_forge_github::keys::KEYS[0]
    );
    assert_eq!(
        engine.domain.forge_connection(FORGE),
        domain::Connection::Connected { id: 9, login: b"app-fixture[bot]".as_slice().into() }
    );
    public::erase(service.engine.as_mut().unwrap(), number);
    crate::engine::answer(service.engine.as_mut().unwrap());
    assert_eq!(service.engine.as_ref().unwrap().forge.starts.len(), 1);
}

#[test]
fn github_replacement_requires_a_readable_app_id() {
    let (_, bundle) = app_bundle();
    for id in [None, Some(b"bad-id".as_slice()), Some(0_u64.to_le_bytes().as_slice())] {
        let mut service = routing_service(4, Duration::from_secs(60));
        if let Some(id) = id {
            row(&mut service, Item::AppId, id);
        }
        let before = service.engine.as_ref().unwrap().setup.next_write;
        let _number = replace(&mut service, bundle.clone());
        stopped_before_plan(&service, b"its records are unreadable");
        assert_eq!(service.engine.as_ref().unwrap().setup.next_write, before);
    }
}
#[test]
fn github_replacement_requires_one_pasted_key() {
    let tokens = Tokens::new(76);
    for items in [&[(2, tokens.api.expose())][..], &[(11, tokens.api.expose()), (3, tokens.git.expose())][..]] {
        let mut service = routing_service(4, Duration::from_secs(60));
        row(&mut service, Item::AppId, &7_u64.to_le_bytes());
        let before = service.engine.as_ref().unwrap().setup.next_write;
        let _number = replace(&mut service, records::encode_pasted(items).unwrap());
        stopped_before_plan(&service, b"the pasted value is not a key");
        assert_eq!(service.engine.as_ref().unwrap().setup.next_write, before);
    }
}
#[test]
fn changed_or_missing_carried_rows_stop_before_any_plan() {
    let (_, bundle) = app_bundle();
    for (present, changed) in [(false, false), (true, true)] {
        let mut service = routing_service(4, Duration::from_secs(60));
        let mut carried = if present {
            carried(&mut service, bundle.clone())
        } else {
            jig_domain_core::Carried { number: records::CARRIED, digest: [0; 32] }
        };
        if changed {
            carried.digest[0] ^= 1;
        }
        crate::route::request(
            service.engine.as_mut().unwrap(),
            root::Request::Replace { forge: FORGE, request: REQUEST, carried },
        );
        stopped_before_plan(&service, b"the pasted value changed");
    }
}
#[test]
#[expect(clippy::match_like_matches_macro, reason = "the step subset uses explicit matches")]
fn full_replacement_answers_busy_without_reading_the_carried_row() {
    const NO_RUN_ROOM: u32 = 0;
    let mut service = routing_service(4, Duration::from_secs(60));
    service.engine.as_mut().unwrap().setup.env.limits.runs = NO_RUN_ROOM;
    let (_, bundle) = app_bundle();
    let carried = carried(&mut service, bundle);
    let engine = service.engine.as_mut().unwrap();
    let before = engine.store.secret_requests;
    crate::route::request(engine, root::Request::Replace { forge: FORGE, request: REQUEST, carried });
    assert_eq!(engine.store.secret_requests, before);
    assert!(engine.setup.no_callers() && engine.setup.staged.is_empty());
    assert!(engine.events.iter().any(|event| match event {
        root::Event::Forge(event) => match event.as_ref() {
            domain::Event::ConnectAnswered {
                request: REQUEST,
                answer:
                    domain::ConnectAnswer::Refused(domain::ForgeRefusal::Full(ForgeFull {
                        table: ForgeTable::SetupRuns,
                        figure: NO_RUN_ROOM,
                    })),
                ..
            } => true,
            _ => false,
        },
        _ => false,
    }));
}
