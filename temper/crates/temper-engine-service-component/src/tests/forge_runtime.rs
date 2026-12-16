//! Record-driven forge runtimes (temper/docs/design/protocol/forge/engine.md, 2).
use super::fixtures;
use crate::{Service, forge};
use skein_forge::github::redirect::{Origin, RESULTS};
use skein_forge_connection::{Event, Request, settings::LogOrigin};
use skein_lib::{List, Secret, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as domain;
use temper_protocol_records::{self as records, Item};
use temper_protocol_records_forge as forge_records;
use temper_protocol_worker_wire::v1::Record;

const NUMBER: u16 = 77;
const PORT: u16 = 3076;

fn record(host: &[u8]) -> domain::ForgeRecord {
    domain::ForgeRecord {
        person: None,
        git_program: Some(b"/data/bin/git".as_slice().into()),
        link_client: None,
        number: NUMBER,
        kind: domain::Kind::Forgejo,
        mode: domain::Mode::Connected,
        state: domain::ForgeState::Kept,
        place: domain::Place {
            api: domain::Address { host: Box::from(host), port: PORT, tls: None },
            git: Box::from(b"http://forge.test:3076".as_slice()),
            web: Some(Box::from(b"http://forge.test:3076".as_slice())),
        },
        read_only: false,
        bot: domain::Bot {
            login: Box::from(b"writer".as_slice()),
            name: Box::from(b"Writer".as_slice()),
            email: Box::from(b"writer@example.test".as_slice()),
        },
        asked: false,
        first: None,
    }
}

fn service(host: &[u8]) -> Service {
    service_record(record(host))
}

fn service_record(record: domain::ForgeRecord) -> Service {
    service_record_with_log_limit(record, None)
}

#[expect(clippy::disallowed_methods, reason = "ordinary fixtures parse their supplied host")]
fn service_record_with_log_limit(record: domain::ForgeRecord, log_limit: Option<u32>) -> Service {
    let host = record.place.api.host.as_ref();
    let port = record.place.api.port;
    let mut settings = fixtures::engine();
    if let Some(log_limit) = log_limit {
        settings.limits.forge_component.log_origins = log_limit;
        settings.limits.forges.log_origins = log_limit;
    }
    fixtures::fill_files(&mut settings);
    let mut service = Service::engine(settings, &fixtures::seeds(), None, List::with_capacity(0)).unwrap();
    let mut store = fixtures::records_store();
    fixtures::commit(&mut store, 1, Box::new([root::Write::Erase(root::Key::Forge(domain::Key::Forge(1)))]));
    assert!(store.host.above.pop().is_some());
    service.engine.as_mut().unwrap().store = store;
    let api = match core::str::from_utf8(host).unwrap().parse::<core::net::IpAddr>() {
        Ok(ip) => jig_protocol_config::Address::Addr(skein_io::Addr::Ip(core::net::SocketAddr::new(ip, port))),
        Err(_) => jig_protocol_config::Address::Host { name: Box::from(host), port },
    };
    let kind = match record.kind {
        domain::Kind::Forgejo => skein_forge_connection::settings::Kind::Forgejo,
        domain::Kind::GitHub => skein_forge_connection::settings::Kind::GitHub,
    };
    let origin = forge_records::origin(kind, &api).encode();
    let user = if record.kind == domain::Kind::GitHub { 9_u64 } else { 42_u64 };
    for (item, bytes) in [
        (Item::Origin, origin),
        (Item::User, Box::from(user.to_le_bytes())),
        (Item::ApiToken, Box::from(b"api-credential".as_slice())),
        (Item::GitToken, Box::from(b"git-credential".as_slice())),
    ] {
        if record.kind == domain::Kind::GitHub && (item == Item::ApiToken || item == Item::GitToken) {
            continue;
        }
        let value = Secret::new(records::encode(item, &bytes).unwrap().into_boxed_slice());
        let engine = service.engine.as_mut().unwrap();
        assert!(
            engine
                .store
                .secrets(Token::new(123), fixtures::application_request(records::number(record.number, item), value))
                .is_none()
        );
        assert!(engine.store.host.above.pop().is_some());
    }
    let engine = service.engine.as_mut().unwrap();
    if record.kind == domain::Kind::GitHub {
        for (item, bytes) in [
            (Item::AppId, Box::from(7_u64.to_le_bytes())),
            (Item::AppSlug, Box::from(b"fixture-app".as_slice())),
            (Item::AppKey, Box::from(skein_fake_forge_github::keys::KEYS[0])),
        ] {
            let value = Secret::new(records::encode(item, &bytes).unwrap().into_boxed_slice());
            assert!(
                engine
                    .store
                    .secrets(
                        Token::new(123),
                        fixtures::application_request(records::number(record.number, item), value)
                    )
                    .is_none()
            );
            assert!(engine.store.host.above.pop().is_some());
        }
    }
    fixtures::commit(
        &mut engine.store,
        2,
        Box::new([root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::Forge(record)) })]),
    );
    assert!(engine.store.host.above.pop().is_some());
    service
}

fn load(service: &mut Service) {
    let mut face = fixtures::ForgeFace::new();
    face.select(NUMBER);
    for _ in 0_u32..256 {
        face.turn(service);
        if service.engine.as_ref().unwrap().domain.ready()
            && service.engine.as_ref().unwrap().forge_records.done()
            && (service.engine.as_ref().unwrap().forge.serving.is_some()
                || !service.engine.as_ref().unwrap().forge.resolving.is_empty())
            && !face.work_pending(service)
        {
            break;
        }
    }
    assert!(!face.work_pending(service), "the forge runtime settles within 256 turns");
    assert!(service.engine.as_ref().unwrap().domain.ready(), "the root restored within 256 turns");
    assert_eq!(service.end(), None);
    assert!(service.engine.as_ref().unwrap().forge_records.done());
    fixtures::discard_drafter_notes(service.notes());
}

#[test]
fn a_kept_record_adds_its_forge_and_connects_from_its_secrets() {
    let mut service = service(b"127.0.0.1");
    load(&mut service);
    let engine = service.engine.as_ref().unwrap();
    let kept = engine.workers.forges.get(NUMBER).unwrap();
    assert_eq!((kept.number, kept.identity, kept.user), (NUMBER, u32::from(NUMBER), 42));
    assert_eq!(kept.mode, domain::Mode::Connected);
    assert_eq!(kept.git_program.as_deref(), Some(b"/data/bin/git".as_slice()));
    assert_eq!(kept.git.as_ref(), b"http://forge.test:3076");
    let (number, access) = engine.forge.starts.get(0).unwrap();
    assert_eq!((*number, access.user), (NUMBER, 42));
    assert_eq!(
        access.credential,
        skein_forge::credential::Credential::Token(Secret::new(Box::from(b"api-credential".as_slice())))
    );
}

#[test]
fn a_record_by_ip_literal_is_reached_at_once() {
    for host in [b"127.0.0.1".as_slice(), b"::1".as_slice()] {
        let mut service = service(host);
        assert!(service.unresolved().is_empty());
        assert!(service.engine.as_ref().unwrap().forge.unreachable(NUMBER).is_none());
        load(&mut service);
        assert_eq!(service.engine.as_ref().unwrap().forge.starts.len(), 1);
    }
}

#[test]
fn a_record_by_host_name_is_held_until_resolved_at_start() {
    let mut service = service(b"forge.test");
    load(&mut service);
    assert_eq!(service.unresolved().as_ref(), &[(NUMBER, Box::from(b"forge.test".as_slice()), PORT)]);
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.forge.starts.is_empty());
    assert_eq!(
        engine.notes.iter().next(),
        Some(&crate::Note::ForgeNotConnected {
            number: NUMBER,
            why: crate::NotConnected::Unreachable { host: Box::from(b"forge.test".as_slice()) },
        })
    );
    assert!(engine.clients.starting.is_some());
    service.resolved(NUMBER, Some(([127, 0, 0, 1], PORT).into()));
    assert!(service.unresolved().is_empty());
    assert!(service.engine.as_ref().unwrap().forge.unreachable(NUMBER).is_none());
    assert_eq!(service.engine.as_ref().unwrap().forge.starts.len(), 1);
    load(&mut service);
    assert!(service.engine.as_ref().unwrap().forge.serving.is_some());
}

#[test]
fn a_forge_family_row_of_any_number_is_kept_by_the_loader() {
    let settings = fixtures::engine();
    let mut loader = forge::records::Loader::new(&settings.limits);
    for number in [0, NUMBER, u16::MAX] {
        loader.loaded(
            Box::new([jig_protocol_store::SecretRow {
                owner: jig_protocol_store::SecretOwner::Application,
                number: records::number(number, Item::User),
                value: jig_protocol_store::SecretValue::Application(Secret::new(
                    records::encode(Item::User, &42_u64.to_le_bytes()).unwrap().into_boxed_slice(),
                )),
            }]),
            None,
        );
        let rows = loader.rows.forge(number).unwrap();
        assert_eq!(rows.get(Item::User).unwrap(), 42_u64.to_le_bytes());
    }
}

#[test]
fn identities_and_tokens_take_a_forge_kept_at_runtime() {
    let mut service = service(b"127.0.0.1");
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let (generation, value) = engine.values.identities.newest(u32::from(NUMBER)).unwrap();
    assert_eq!(generation, 1);
    let mut reader = skein_lib::Reader::new(value.expose());
    let identity =
        temper_protocol_worker_wire::v1::Identity::decode(&engine.workers.encoding.limits, &mut reader).unwrap();
    assert_eq!(identity.login.as_ref(), b"writer");
    let temper_protocol_worker_wire::v1::Kind::Forgejo(token) = &identity.kind else { panic!("Forgejo identity") };
    assert_eq!(token.token.expose(), b"git-credential");
    let mut github = record(b"127.0.0.1");
    github.number = NUMBER + 1;
    github.kind = domain::Kind::GitHub;
    let number = github.number;
    let origin =
        forge_records::Origin { kind: skein_forge_connection::settings::Kind::GitHub, api: "127.0.0.1:3076".into() }
            .encode();
    for (item, bytes) in [
        (Item::Origin, origin),
        (Item::User, Box::from(9_u64.to_le_bytes())),
        (Item::AppId, Box::from(7_u64.to_le_bytes())),
        (Item::AppSlug, Box::from(b"fixture-app".as_slice())),
        (Item::AppKey, Box::from(skein_fake_forge_github::keys::KEYS[0])),
    ] {
        engine.forge_records.rows.push(
            records::number(number, item),
            Secret::new(records::encode(item, &bytes).unwrap().into_boxed_slice()),
            4096,
        );
    }
    crate::route::request(engine, root::Request::ForgeKept(Box::new(github)));
    forge::tokens::token(
        engine,
        number,
        7,
        skein_forge_connection::Account { id: 9, login: Box::from(b"account".as_slice()) },
        Secret::new(Box::from(b"installation-token".as_slice())),
        skein_lib::Wall::from_nanos(u64::MAX),
    );
    forge::tokens::connected(engine, number);
    assert_eq!(forge::tokens::account(&engine.values.tokens, number, b"account"), Some(9));
    assert!(engine.values.identities.newest(u32::from(number)).is_some());
}

#[test]
fn a_failed_resolution_keeps_the_forge_held_and_allows_startup_to_finish() {
    let mut service = service(b"forge.test");
    load(&mut service);
    service.resolved(NUMBER, None);
    load(&mut service);
    assert!(service.unresolved().is_empty());
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.forge.serving.is_some());
    assert!(engine.forge.starts.is_empty());
    assert!(engine.forge.unreachable(NUMBER).is_some());
    service.resolved(NUMBER, Some(([127, 0, 0, 1], PORT).into()));
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
}

#[test]
fn a_host_kept_after_serving_stays_held_until_the_next_start() {
    let mut service = service(b"127.0.0.1");
    load(&mut service);
    let mut later = record(b"later.test");
    later.number = NUMBER + 1;
    crate::route::request(service.engine.as_mut().unwrap(), root::Request::ForgeKept(Box::new(later)));
    assert!(service.unresolved().is_empty());
    let before = service.engine.as_ref().unwrap().forge.starts.len();
    service.resolved(NUMBER + 1, Some(([127, 0, 0, 1], PORT).into()));
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.forge.unreachable(NUMBER + 1).is_some());
    assert_eq!(engine.forge.starts.len(), before);
}

#[test]
fn a_name_resolved_at_start_serves_a_later_record_on_its_own_port() {
    let mut service = service(b"forge.test");
    load(&mut service);
    service.resolved(NUMBER, Some(([127, 0, 0, 1], PORT).into()));
    load(&mut service);
    let mut later = record(b"forge.test");
    later.number = NUMBER + 1;
    later.place.api.port = PORT + 1;
    crate::route::request(service.engine.as_mut().unwrap(), root::Request::ForgeKept(Box::new(later)));
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.workers.forges.get(NUMBER + 1).is_some());
    assert!(engine.forge.unreachable(NUMBER + 1).is_none());
    assert!(service.unresolved().is_empty());
}

#[test]
fn an_add_refused_by_the_component_drops_the_runtime_and_names_its_host() {
    let mut service = service(b"127.0.0.1");
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    engine.forge.env.limits.forges = 1;
    let mut later = record(b"full.test");
    later.number = NUMBER + 1;
    crate::route::request(engine, root::Request::ForgeKept(Box::new(later)));
    assert!(engine.workers.forges.get(NUMBER).is_some());
    assert!(engine.workers.forges.get(NUMBER + 1).is_none());
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::ForgeNotConnected {
            number: NUMBER + 1,
            why: crate::NotConnected::Unreachable { host: Box::from(b"full.test".as_slice()) },
        })
    );
}

fn roots() -> skein_tls::Config {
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
    skein_tls::Config::from_der(core::slice::from_ref(&root), &[]).unwrap().0
}

#[test]
fn a_kept_github_uses_the_machine_endpoint_and_the_records_tls_name() {
    let mut service = service(b"127.0.0.1");
    let roots = roots();
    service.configure_forge_runtime(
        crate::ForgeRuntime {
            log_family: None,
            log_origins: List::with_capacity(0),
            number: 0,
            address: ([192, 0, 2, 9], 443).into(),
            transport: skein_forge_connection::settings::Transport::Tls {
                server_name: skein_tls::Name::new("api.github.test").unwrap(),
                trust: roots.clone(),
            },
        },
        roots,
    );
    let mut github = record(b"api.github.test");
    github.number = NUMBER + 1;
    github.kind = domain::Kind::GitHub;
    github.place.api.port = 8443;
    github.place.api.tls = Some(Box::from(b"certificate.github.test".as_slice()));
    crate::route::request(service.engine.as_mut().unwrap(), root::Request::ForgeKept(Box::new(github)));
    let engine = service.engine.as_ref().unwrap();
    assert!(
        engine.values.tokens.same_identity(&crate::settings::Identity {
            number: u32::from(NUMBER + 1),
            forge: NUMBER + 1,
            token: Secret::new(Box::new([])),
            login: Box::new([]),
            author: crate::settings::Author { name: Box::new([]), email: Box::new([]) },
        }),
        "GitHub uses installation login and App author defaults"
    );
    let configured = engine.workers.forges.get(NUMBER + 1).unwrap();
    let endpoint = crate::forges::endpoint(engine, configured).unwrap();
    assert_eq!(endpoint.address, skein_io::Addr::Ip(([192, 0, 2, 9], 8443).into()));
    assert_eq!(endpoint.log_family, None);
    let skein_forge_connection::settings::Transport::Tls { server_name, .. } = endpoint.transport else {
        panic!("TLS endpoint")
    };
    let skein_tls::Server::Dns(name) = server_name.server() else { panic!("DNS name") };
    assert_eq!(name, "certificate.github.test");
    assert!(service.unresolved().is_empty());
}

fn github_record(number: u16) -> domain::ForgeRecord {
    let mut record = record(b"api.github.com");
    record.number = number;
    record.kind = domain::Kind::GitHub;
    record.place.api.port = 443;
    record.place.api.tls = Some(Box::from(b"api.github.com".as_slice()));
    record
}
#[expect(clippy::disallowed_macros, reason = "the fixture spells different members of the results family")]
fn results_origin(number: u32) -> Origin {
    Origin {
        tls: true,
        host: format!("productionresultssa{number}.blob.core.windows.net").into_bytes().into_boxed_slice(),
        port: 443,
    }
}
fn configure_unresolved_github(service: &mut Service) {
    let roots = roots();
    service.configure_forge_runtime(
        crate::ForgeRuntime {
            log_family: Some(RESULTS),
            number: 0,
            address: forge::HELD_ADDRESS,
            transport: skein_forge_connection::settings::Transport::Tls {
                server_name: skein_tls::Name::new("api.github.com").unwrap(),
                trust: roots.clone(),
            },
            log_origins: List::with_capacity(0),
        },
        roots,
    );
}
fn github_service() -> Service {
    let mut service = service_record(github_record(NUMBER));
    configure_unresolved_github(&mut service);
    service
}

#[test]
fn forgejo_alone_never_wants_github_names() {
    let mut service = service(b"127.0.0.1");
    configure_unresolved_github(&mut service);
    assert!(service.engine.as_ref().unwrap().unresolved_github().is_none());
    load(&mut service);
    let mut face = fixtures::ForgeFace::new();
    for _ in 0_u32..4 {
        face.turn(&mut service);
        let engine = service.engine.as_ref().unwrap();
        assert!(engine.forge.serving.is_some());
        assert!(engine.unresolved_github().is_none());
    }
}

#[test]
fn a_restored_github_waits_without_holding_serving_then_connects_on_its_records_port() {
    let mut service = github_service();
    assert!(service.engine.as_ref().unwrap().unresolved_github().is_none());
    load(&mut service);
    assert!(service.unresolved().is_empty());
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.forge.serving.is_some());
    assert!(engine.forge.starts.is_empty());
    assert!(engine.notes.is_empty(), "a waiting forge is not refused: {:?}", engine.notes);
    for _ in 0_u32..2 {
        assert_eq!(engine.unresolved_github(), Some((Box::from(b"api.github.com".as_slice()), 443)));
    }
    engine.resolved_github(b"unrelated.test", None);
    assert_eq!(engine.forge.github_waiting.len(), 1);
    assert!(
        crate::forges::endpoint(engine, engine.workers.forges.get(NUMBER).unwrap()).unwrap().log_origins.is_empty()
    );
    let mut also_waiting = github_record(NUMBER + 1);
    also_waiting.place.api.port = 8443;
    crate::route::request(engine, root::Request::ForgeKept(Box::new(also_waiting)));
    assert_eq!(engine.forge.github_waiting.len(), 2);
    engine.resolved_github(b"api.github.com", Some(([192, 0, 2, 9], 9999).into()));
    assert_eq!(engine.forge.starts.len(), 1);
    let mut connected = false;
    for request in &engine.forge.io {
        if let skein_io::Request::Connect { addr, .. } = request {
            assert_eq!(*addr, skein_io::Addr::Ip(([192, 0, 2, 9], 443).into()));
            connected = true;
        }
    }
    assert!(connected, "the component dials the answered API address, never the placeholder");
    let configured = engine.workers.forges.get(NUMBER).unwrap();
    assert_eq!(
        crate::forges::endpoint(engine, configured).unwrap().address,
        skein_io::Addr::Ip(([192, 0, 2, 9], 443).into())
    );
    assert!(engine.forge.github_waiting.is_empty());
    let mut later = github_record(NUMBER + 2);
    later.place.api.port = 8443;
    crate::route::request(engine, root::Request::ForgeKept(Box::new(later)));
    assert!(!engine.forge.github_waiting.contains_key(&(NUMBER + 2)));
    assert!(engine.forge.unreachable(NUMBER + 2).is_none());
    for number in [NUMBER + 1, NUMBER + 2] {
        assert_eq!(
            crate::forges::endpoint(engine, engine.workers.forges.get(number).unwrap()).unwrap().address,
            skein_io::Addr::Ip(([192, 0, 2, 9], 8443).into())
        );
    }
}

#[test]
fn a_failed_github_api_holds_later_forges_and_never_asks_for_results() {
    let mut service = github_service();
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    engine.resolved_github(b"api.github.com", None);
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::ForgeNotConnected {
            number: NUMBER,
            why: crate::NotConnected::Unreachable { host: Box::from(b"api.github.com".as_slice()) },
        })
    );
    crate::route::request(engine, root::Request::ForgeKept(Box::new(github_record(NUMBER + 1))));
    assert_eq!(engine.forge.unreachable(NUMBER + 1).as_deref(), Some(b"api.github.com".as_slice()));
    assert!(engine.forge.starts.is_empty());
    assert!(engine.unresolved_github().is_none());
    engine.resolved_github(b"api.github.com", Some(([192, 0, 2, 9], 443).into()));
    assert!(engine.unresolved_github().is_none());
    assert!(engine.forge.starts.is_empty());
}

fn asked(engine: &mut crate::engine::Engine, forge: u16, origin: &Origin) {
    engine.forge.above.push(Event::Resolve { forge, origin: origin.clone() });
    crate::engine::forge_pass(engine);
}

fn resolve_api(engine: &mut crate::engine::Engine) {
    engine.resolved_github(b"api.github.com", Some(([192, 0, 2, 9], 443).into()));
}

#[test]
fn results_names_wait_for_a_redirect() {
    let mut service = service_record(github_record(1));
    configure_unresolved_github(&mut service);
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    resolve_api(engine);
    let endpoint = crate::forges::endpoint(engine, engine.workers.forges.get(1).unwrap()).unwrap();
    assert_eq!(endpoint.log_family, Some(RESULTS));
    assert!(endpoint.log_origins.is_empty());
    assert!(engine.unresolved_github().is_none());
    assert!(engine.forge.log_origins.is_empty());

    let origin = results_origin(31);
    asked(engine, 1, &origin);
    assert_eq!(engine.unresolved_github(), Some((origin.host.clone(), 443)));
    let address = ([192, 0, 2, 31], 443).into();
    engine.resolved_github(&origin.host, Some(address));
    assert_eq!(engine.forge.log_origins.as_slice(), &[(1, LogOrigin { origin, address: skein_io::Addr::Ip(address) })]);
    assert!(engine.unresolved_github().is_none());
    assert!(engine.notes.is_empty());
}

#[test]
fn results_asks_share_a_lookup_in_arrival_order_after_the_api() {
    let mut service = github_service();
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let mut other = github_record(NUMBER + 1);
    other.place.api.host = b"192.0.2.10".as_slice().into();
    crate::route::request(engine, root::Request::ForgeKept(Box::new(other)));
    crate::route::request(engine, root::Request::ForgeKept(Box::new(github_record(NUMBER + 2))));
    let first = results_origin(31);
    let next = results_origin(30);
    // The IP-configured forge can start asking while another forge's API still waits.
    asked(engine, NUMBER + 1, &first);
    asked(engine, NUMBER + 1, &next);
    assert_eq!(engine.unresolved_github(), Some((b"api.github.com".as_slice().into(), 443)));
    resolve_api(engine);
    let also_first = Origin { host: b"PRODUCTIONRESULTSSA31.BLOB.CORE.WINDOWS.NET".as_slice().into(), ..first.clone() };
    asked(engine, NUMBER, &also_first);
    assert_eq!(engine.unresolved_github(), Some((first.host.clone(), 443)));
    let address = ([192, 0, 2, 31], 8443).into();
    engine.resolved_github(&first.host, Some(address));
    let address = skein_io::Addr::Ip(([192, 0, 2, 31], 443).into());
    assert_eq!(
        engine.forge.log_origins.as_slice(),
        &[(NUMBER + 1, LogOrigin { origin: first, address }), (NUMBER, LogOrigin { origin: also_first, address })],
        "only the forges that asked for this name get the address, at the origin's port"
    );
    assert_eq!(engine.unresolved_github(), Some((next.host.clone(), 443)));
    engine.resolved_github(&next.host, Some(([192, 0, 2, 30], 443).into()));
    assert!(engine.unresolved_github().is_none());
}

#[test]
fn removing_and_readding_a_forge_drops_its_pending_ask() {
    let mut service = github_service();
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    resolve_api(engine);
    let origin = results_origin(31);
    asked(engine, NUMBER, &origin);
    let readded = engine.workers.forges.remove(NUMBER).unwrap();
    engine.forge.down(Request::Remove { forge: NUMBER });
    assert!(crate::forges::keep(engine, readded));
    assert!(engine.unresolved_github().is_none());
    engine.resolved_github(&origin.host, Some(([192, 0, 2, 31], 443).into()));
    assert!(engine.forge.log_origins.is_empty());
}

#[test]
fn unresolved_results_are_answered_to_each_asker_but_named_once() {
    let mut service = github_service();
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    resolve_api(engine);
    crate::route::request(engine, root::Request::ForgeKept(Box::new(github_record(NUMBER + 1))));
    let origin = results_origin(31);
    for (forges, noted) in [([NUMBER, NUMBER + 1], true), ([NUMBER + 1, NUMBER], false)] {
        engine.forge.unresolved_log_origins.clear();
        for forge in forges {
            asked(engine, forge, &origin);
        }
        assert_eq!(engine.unresolved_github(), Some((origin.host.clone(), 443)), "a later ask retries the lookup");
        engine.resolved_github(&origin.host, None);
        assert_eq!(engine.unresolved_github(), None);
        assert_eq!(
            engine.forge.unresolved_log_origins.as_slice(),
            &[(forges[0], origin.clone()), (forges[1], origin.clone())]
        );
        assert!(engine.forge.log_origins.is_empty());
        assert_eq!(
            engine.notes.pop(),
            noted.then_some(crate::Note::GitHubLogOriginUnresolved { origin: origin.clone() })
        );
        assert!(engine.notes.is_empty());
    }
}

fn small_log_limit_service() -> Service {
    let mut service = service_record_with_log_limit(github_record(NUMBER), Some(2));
    configure_unresolved_github(&mut service);
    load(&mut service);
    resolve_api(service.engine.as_mut().unwrap());
    service
}

#[test]
fn unresolved_results_log_memory_forgets_the_oldest_at_its_bound() {
    let mut service = small_log_limit_service();
    let engine = service.engine.as_mut().unwrap();
    for (host, noted) in [(31, true), (32, true), (31, false), (33, true), (32, false), (31, true)] {
        let origin = results_origin(host);
        asked(engine, NUMBER, &origin);
        assert_eq!(engine.unresolved_github(), Some((origin.host.clone(), 443)));
        engine.resolved_github(&origin.host, None);
        assert_eq!(engine.notes.pop(), noted.then_some(crate::Note::GitHubLogOriginUnresolved { origin }));
        assert!(engine.notes.is_empty());
    }
}

#[test]
fn results_asks_past_the_per_forge_bound_are_refused_at_once() {
    let mut service = small_log_limit_service();
    let engine = service.engine.as_mut().unwrap();
    crate::route::request(engine, root::Request::ForgeKept(Box::new(github_record(NUMBER + 1))));
    let first = results_origin(31);
    let second = results_origin(32);
    let excess = results_origin(33);
    asked(engine, NUMBER, &first);
    asked(engine, NUMBER, &second);
    asked(engine, NUMBER + 1, &excess);
    assert!(engine.forge.unresolved_log_origins.is_empty());
    asked(engine, NUMBER, &excess);
    assert_eq!(engine.forge.unresolved_log_origins.as_slice(), &[(NUMBER, excess.clone())]);
    assert!(engine.notes.is_empty(), "the resolver did not fail");
    for asked in [first, second, excess] {
        assert_eq!(engine.unresolved_github(), Some((asked.host.clone(), 443)));
        engine.resolved_github(&asked.host, Some(([192, 0, 2, 31], 443).into()));
    }
    assert_eq!(engine.unresolved_github(), None);
}

#[test]
fn results_and_lookalike_facts_are_logged_and_visible_like_other_refused_origins() {
    let mut service = github_service();
    load(&mut service);
    let engine = service.engine.as_mut().unwrap();
    resolve_api(engine);
    let results = results_origin(1);
    for origin in [
        results.clone(),
        Origin {
            host: b"productionresultssa1.blob.core.windows.net.example.test".as_slice().into(),
            ..results.clone()
        },
        Origin { host: b"productionresultssa1x.blob.core.windows.net".as_slice().into(), ..results.clone() },
        Origin { port: 444, ..results.clone() },
        Origin { tls: false, ..results },
    ] {
        engine
            .forge
            .above
            .push(Event::Fact { forge: NUMBER, fact: skein_forge_connection::Fact::Origin { origin: origin.clone() } });
        crate::engine::forge_pass(engine);
        assert_eq!(engine.notes.pop(), Some(crate::Note::ForgeOrigin { number: NUMBER, origin: origin.clone() }));
        assert_eq!(
            engine.forge.origins.rows(engine.domain.forges()).rows[0].ended,
            Some(forge::origins::text(&origin))
        );
    }
    assert_eq!(engine.unresolved_github(), None, "diagnostic facts never trigger a lookup");
}

const FAKE_API: core::net::SocketAddr =
    core::net::SocketAddr::V4(core::net::SocketAddrV4::new(core::net::Ipv4Addr::LOCALHOST, 3000));
const FAKE_REPOSITORY: u32 = 2;

fn serve_github_request(
    service: &mut Service,
    face: &mut fixtures::ForgeFace,
    github: &mut skein_forge_kit::github::Fake,
    expected: &[u8],
) {
    let request = face.take_sent();
    assert!(request.starts_with(expected), "expected request {:?}, statuses {:?}", expected, github.statuses());
    face.answer(service, &github.serve(&request, skein_forge_kit::github::WALL_BASE));
}

fn fake_log_service() -> (Service, fixtures::ForgeFace, skein_forge_kit::github::Fake, Origin) {
    use skein_forge::api::{Answer, Op, Read, Repository};
    use skein_forge::github::redirect::Family;
    use skein_forge_kit::github::{BLOB_ADDRESS, Fake, WALL_BASE};

    let mut record = github_record(1);
    record.place.api = domain::Address { host: b"127.0.0.1".as_slice().into(), port: FAKE_API.port(), tls: None };
    let mut service = service_record(record);
    let engine = service.engine.as_mut().unwrap();
    let accepted = records::encode(Item::Accepted, &1_u64.to_le_bytes()).unwrap();
    assert!(
        engine
            .store
            .secrets(
                Token::new(123),
                fixtures::application_request(
                    records::number(1, Item::Accepted),
                    Secret::new(accepted.into_boxed_slice())
                ),
            )
            .is_none()
    );
    assert!(engine.store.host.above.pop().is_some());
    service.configure_forge_runtime(
        crate::ForgeRuntime {
            number: 0,
            address: FAKE_API,
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
            log_origins: List::with_capacity(0),
            log_family: Some(Family { tls: false, port: BLOB_ADDRESS.port(), ..RESULTS }),
        },
        roots(),
    );
    let origin = Origin { tls: false, port: BLOB_ADDRESS.port(), ..results_origin(31) };
    let mut github = Fake::job_logs(7, Some(b"http://productionresultssa31.blob.core.windows.net:3001"), None);
    let mut face = fixtures::ForgeFace::new();
    face.set_wall(WALL_BASE);
    face.capture_answers();
    face.connected(&mut service);
    for expected in [
        b"GET /app/installations?per_page=100&page=1 ".as_slice(),
        b"GET /app/installations?per_page=100&page=2 ",
        b"POST /app/installations/1/access_tokens ",
        b"POST /app/installations/1/access_tokens ",
        b"POST /graphql ",
    ] {
        serve_github_request(&mut service, &mut face, &mut github, expected);
    }
    assert!(service.engine.as_ref().unwrap().unresolved_github().is_none());
    service.engine.as_mut().unwrap().forge.down(Request::Call {
        call: Token::new(1),
        repository: Repository { forge: 1, repository: 0 },
        op: Op::Read(Read::Locate { owner: b"acme".as_slice().into(), name: b"widgets".as_slice().into() }),
    });
    face.connected(&mut service);
    serve_github_request(&mut service, &mut face, &mut github, b"GET /repos/acme/widgets ");
    let answers = face.take_answers();
    let [located] = answers.as_ref() else { panic!("one locate answer, got {answers:?}") };
    assert_eq!(located.result, Ok(Answer::Located { repository: FAKE_REPOSITORY }));
    fixtures::discard_drafter_notes(service.notes());
    (service, face, github, origin)
}

fn ask_for_fake_job_log(
    service: &mut Service,
    face: &mut fixtures::ForgeFace,
    github: &mut skein_forge_kit::github::Fake,
    origin: &Origin,
    call: Token,
) {
    use skein_forge::api::{JobAttempt, LogPart, Op, Read, Repository};
    let head = skein_fake_forge_forgejo::routes::object(1).bytes;
    service.engine.as_mut().unwrap().forge.down(Request::Call {
        call,
        repository: Repository { forge: 1, repository: FAKE_REPOSITORY },
        op: Op::Read(Read::Job {
            part: LogPart::End,
            attempt: JobAttempt { head, run: 1, job: 1, attempt: 1 },
            max_bytes: 8,
        }),
    });
    face.connected(service);
    serve_github_request(service, face, github, b"GET /repos/acme/widgets/actions/jobs/1 ");
    serve_github_request(service, face, github, b"GET /repos/acme/widgets/actions/jobs/1/logs ");
    assert!(face.take_answers().is_empty(), "the read waits for the names stage");
    assert!(github.blob_records().is_empty(), "no blob request before resolution");
    assert_eq!(service.engine.as_ref().unwrap().unresolved_github(), Some((origin.host.clone(), origin.port)));
}

#[test]
fn a_results_redirect_reads_the_fake_blob_after_resolution() {
    use skein_forge::api::Answer;
    use skein_forge_kit::github::{BLOB_ADDRESS, WALL_BASE};
    let (mut service, mut face, mut github, origin) = fake_log_service();
    let call = Token::new(2);
    ask_for_fake_job_log(&mut service, &mut face, &mut github, &origin, call);
    service.engine.as_mut().unwrap().resolved_github(&origin.host, Some(BLOB_ADDRESS));
    face.select(2); // The fake blob is on 3001, not the API's 3000.
    face.connected(&mut service);
    let request = face.take_sent();
    assert!(request.starts_with(b"GET /logs/2/1/1?"));
    face.answer(&mut service, &github.blob(&request, WALL_BASE));
    let answers = face.take_answers();
    let [answer] = answers.as_ref() else { panic!("one log answer") };
    assert_eq!(answer.call, call);
    let Ok(Answer::Job { log, truncated, .. }) = &answer.result else { panic!("job log: {:?}", answer.result) };
    assert_eq!(log.as_ref(), b" failed\n");
    assert!(*truncated);
    assert_eq!(github.blob_records().len(), 1);
    assert!(service.engine.as_ref().unwrap().unresolved_github().is_none());
    assert!(service.notes().is_empty());
}

#[test]
fn an_unresolved_results_redirect_refuses_the_fake_job_log_and_names_it_once() {
    use skein_forge::api::Error;
    let (mut service, mut face, mut github, origin) = fake_log_service();
    for (call, noted) in [(Token::new(2), true), (Token::new(3), false)] {
        ask_for_fake_job_log(&mut service, &mut face, &mut github, &origin, call);
        service.engine.as_mut().unwrap().resolved_github(&origin.host, None);
        face.turn(&mut service);
        let answers = face.take_answers();
        let [answer] = answers.as_ref() else { panic!("one refusal") };
        assert_eq!((answer.call, &answer.result), (call, &Err(Error::Refused)));
        assert_eq!(
            service.notes().pop(),
            noted.then_some(crate::Note::GitHubLogOriginUnresolved { origin: origin.clone() })
        );
        assert!(service.notes().is_empty());
        assert!(service.engine.as_ref().unwrap().unresolved_github().is_none());
        assert!(github.blob_records().is_empty());
    }
}

#[test]
fn plaintext_outside_loopback_is_refused_when_the_record_is_kept() {
    let mut service = service(b"127.0.0.1");
    let mut remote = record(b"192.0.2.7");
    remote.number = NUMBER + 1;
    let pending = service.engine.as_ref().unwrap().forge.io.len();
    crate::route::request(service.engine.as_mut().unwrap(), root::Request::ForgeKept(Box::new(remote)));
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.workers.forges.get(NUMBER + 1).is_none());
    assert!(engine.forge.component.start(NUMBER + 1).is_none());
    assert_eq!(engine.forge.io.len(), pending);
}
