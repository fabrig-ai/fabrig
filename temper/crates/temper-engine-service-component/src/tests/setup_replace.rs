#![expect(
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
