use super::fixtures;
use jig_domain_core::{self as core, settings};
use jig_protocol_config::{Path, Segment, What};

#[test]
fn an_in_process_engine_address_naming_no_listener_is_refused() {
    let orphan =
        fixtures::with(fixtures::WORKER_DOCUMENT, br#""socket":"127.0.0.1:7200""#, br#""in_process":"workers""#);
    let combined = fixtures::with(
        &fixtures::combined_document(),
        br#""tasks.result_bytes":32"#,
        br#""authority.projects":1,"tasks.result_bytes":32"#,
    );
    let other = fixtures::with(&combined, br#""in_process":"workers""#, br#""in_process":"absent""#);
    for (label, document) in [("no engine", orphan), ("another listener", other)] {
        let found = crate::named(&document).expect_err(label);
        assert_eq!(found.problems.len(), 1, "{label}");
        let problem = found.problems.get(0).expect(label);
        assert_eq!(problem.path, Path::root().member(b"workers").child(Segment::Index(0)).member(b"engine"), "{label}");
        assert_eq!(problem.what, What::Refers, "{label}");
    }
}

#[test]
fn a_template_grace_past_the_tasks_limit_refuses_the_service_start() {
    let document = fixtures::with(&fixtures::engine_document(), br#""grace_ms": 5000"#, br#""grace_ms": 600001"#);
    let found = crate::named(&document).expect_err("template grace");
    assert_eq!(found.problems.get(0).expect("problem").what, What::Grace { template: 1 });
}

#[test]
fn starts_only_with_room_for_the_encoded_charter() {
    const MEMBER: &[u8] = b"hub.charter_bytes";
    let stock = fixtures::engine_document();
    let start = |document| crate::startup(document, &fixtures::files(document), None, &fixtures::seeds(), None, None);
    let mut service = start(&stock).expect("stock startup");
    let engine = fixtures::engine(&mut service);
    let charter = engine.domain.settings().charter(1).expect("stock charter");
    let catalogue = settings::catalogue::entries(engine.domain.settings());
    let bound = engine.charter_room.encoded_bound(charter, &catalogue).expect("stock charter bound");
    let exact = with_charter_room(&stock, bound);
    start(&exact).expect("the bound fits exactly");
    let room = bound - 1;
    let short = with_charter_room(&stock, room);
    let refused = start(&short).err().expect("the hub has one byte too little");
    let found = refused.problems.get(0).expect("charter room diagnostic");
    assert_eq!(found.path, Path::root().member(b"engine").member(b"charters").child(Segment::Index(0)));
    assert_eq!(
        found.what,
        What::Capacity { member: MEMBER, configured: u32::try_from(room).unwrap(), requires: MEMBER, required: bound }
    );
}

fn with_charter_room(document: &[u8], room: u64) -> Box<[u8]> {
    let override_room =
        fixtures::join(&[br#""overrides": {"hub.charter_bytes":"#, skein_lib::Decimal::of(room).as_bytes(), b","]);
    fixtures::with(document, br#""overrides": {"#, &override_room)
}

fn exact_charter_room() -> (Box<[u8]>, u64) {
    let stock = fixtures::engine_document();
    let mut service = fixtures::started(&stock);
    let engine = fixtures::engine(&mut service);
    let current = engine.domain.settings();
    let bound =
        engine.charter_room.encoded_bound(current.charter(1).unwrap(), &settings::catalogue::entries(current)).unwrap();
    (with_charter_room(&stock, bound), bound)
}

fn charter_overlay(short: bool) -> settings::Value {
    let mut overlay = settings::Overlay::empty();
    overlay.waiting = Some(skein_lib::Duration::from_secs(2));
    if !short {
        overlay.instructions = b"extra".as_slice().into();
    }
    settings::Value::Overlay(Box::new(overlay))
}

#[test]
fn a_charter_change_fits_before_it_can_apply() {
    use jig_domain_people as people;
    let (document, room) = exact_charter_room();
    let mut driven = fixtures::Driven::started(&document);
    let setting = settings::Setting::Charter(1);
    for (key, short) in [(1_u8, true), (2, false)] {
        let against = fixtures::engine(&mut driven.service).domain.settings().newest();
        driven.party({
            let change = Box::new(settings::Change {
                against,
                running: settings::Running::Stays,
                items: Box::new([settings::Item { setting, edit: settings::Edit::Set(charter_overlay(short)) }]),
            });
            core::engine::party::In::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: skein_lib::ReplyTo::new(skein_lib::Token::new(u64::from(key))),
                        sign_in: driven.sign_in.raw(),
                        key: [key; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [key; 32],
                        projects: settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(core::Carrying::Settings(change)),
                models: Box::new([]),
            }
        });
        driven.commit_all();
        let current = fixtures::engine(&mut driven.service).domain.settings();
        if short {
            assert!(current.changed(setting), "fitting charter applied: {:?}", driven.reply);
            assert!(current.newest() > against);
        } else {
            let why = jig_protocol_charter::Unfit { charter: 1, bound: Some(room + 7), room }.words();
            assert_eq!(driven.reply, Some(people::Reply::Refused(people::Refusal::Judged { at: 0, setting, why })));
            assert_eq!(current.newest(), against);
        }
    }
}

#[test]
fn a_restored_charter_fits_before_the_start_leaves_load_core() {
    use crate::{End, Stop};
    use core::start::{Failure, Phase};
    use jig_protocol_store::{Event as StoreEvent, Row, restore::Item};
    let (document, _) = exact_charter_room();
    for short in [true, false] {
        let mut service = fixtures::started(&document);
        fixtures::turn(&mut service);
        let engine = fixtures::engine(&mut service);
        let Some(StoreEvent::Page { owner, .. }) = engine.store.host.above.pop() else { panic!("LoadCore page") };
        let setting = settings::Setting::Charter(1);
        let settings = jig_test_domain::initial_settings_current(engine.domain.settings());
        let mut items = skein_lib::List::with_capacity(u32::try_from(settings.len() + 1).unwrap());
        for row in settings {
            items.push(Item::Row(Row::Jig(row))).unwrap();
        }
        let changed = settings::Record::Changed {
            setting,
            changed: settings::Changed { value: Some(charter_overlay(short)), revision: 1 },
        };
        items.push(Item::Row(Row::Jig(core::Record::Core(core::CoreRecord::Settings(changed))))).unwrap();
        engine.store.host.above.push(StoreEvent::Page { owner, items: items.into_boxed(), next: None });
        for _ in 0..64_u32 {
            fixtures::turn(&mut service);
            if service.end().is_some() || fixtures::engine(&mut service).domain.ready() {
                break;
            }
        }
        if short {
            assert!(service.end().is_none(), "fitting restore: {:?}", service.end());
            let domain = &fixtures::engine(&mut service).domain;
            assert!(domain.ready());
            assert!(domain.settings().changed(setting));
        } else {
            assert_eq!(
                service.end(),
                Some(&End::Stopped(Stop::StartCore {
                    phase: Some(Phase::LoadCore),
                    failure: Failure::Settings {
                        failure: settings::Failure { setting, fault: settings::Fault::Shape, detail: None },
                        changed: true,
                    },
                }))
            );
        }
    }
}

#[test]
fn a_service_whose_operations_cannot_close_a_conversation_is_refused() {
    let document = fixtures::with(
        &fixtures::engine_document(),
        br#""overrides": {"#,
        br#""overrides": {"people.operations":4,"tasks.delegates":4,"#,
    );
    let found = crate::named(&document).expect_err("operations per request");
    let problem = found.problems.get(0).expect("problem");
    assert_eq!(
        problem.path,
        Path::root().member(b"engine").member(b"limits").member(b"overrides").member(b"tasks.delegates")
    );
    assert_eq!(
        problem.what,
        What::Capacity { member: b"tasks.delegates", configured: 4, requires: b"people.operations", required: 5 }
    );
}

#[test]
#[expect(clippy::type_complexity, reason = "the table pairs enabled clients with their diagnostic paths")]
fn a_link_on_a_non_loopback_listener_refuses_the_start() {
    let rows: &[(&[u8], &[&[&[u8]]])] = &[
        (br#""link": true"#, &[&[b"application", b"server", b"listener"], &[b"engine", b"clients", b"link"]]),
        (
            br#""link": false, "approval": true"#,
            &[&[b"application", b"server", b"listener"], &[b"engine", b"clients", b"approval"]],
        ),
        (
            br#""link": true, "approval": true"#,
            &[
                &[b"application", b"server", b"listener"],
                &[b"engine", b"clients", b"link"],
                &[b"engine", b"clients", b"approval"],
            ],
        ),
    ];
    for listener in [br#"{"socket":"[::]:7100"}"#.as_slice(), br#"{"socket":"192.0.2.1:7100"}"#] {
        for (clients, paths) in rows {
            let document = fixtures::with_server_listener(listener);
            let document = fixtures::with(&document, br#""link": true"#, clients);
            let found = crate::startup::parse(&document).expect_err("off-loopback link");
            let actual = fixtures::paths(&found);
            assert_eq!(actual.len(), paths.len(), "{listener:?}, {clients:?}");
            for (actual, expected) in actual.iter().zip(*paths) {
                assert_eq!(*actual, fixtures::path(expected), "{listener:?}, {clients:?}");
            }
            for problem in &found.problems {
                assert_eq!(problem.what, What::Plaintext);
            }
        }
    }
}

#[test]
fn a_clients_listener_on_a_public_address_is_refused() {
    let document = fixtures::with_server_listener(br#"{"socket":"192.0.2.1:7100"}"#);
    let document = fixtures::with(&document, b"\"link\": true", b"\"link\": false");
    let found = crate::startup::parse(&document).expect_err("public listener");
    assert_eq!(*fixtures::paths(&found), [fixtures::path(&[b"application", b"server", b"listener"])]);
    assert_eq!(found.problems.get(0).expect("listener").what, What::Plaintext);
}

#[test]
fn an_engine_clients_member_naming_a_listener_is_refused() {
    let document = fixtures::with(
        &fixtures::engine_document(),
        br#""clients": {"#,
        br#""clients": {"listener":{"socket":"127.0.0.1:7100"},"#,
    );
    let found = crate::startup::parse(&document).expect_err("unknown listener");
    assert_eq!(*fixtures::paths(&found), [fixtures::path(&[b"engine", b"clients", b"listener"])]);
    assert_eq!(found.problems.get(0).expect("listener").what, What::Unknown);
}

#[test]
fn the_server_listens_where_the_application_member_says() {
    const PORT: u16 = 7199;
    let document = fixtures::with_server_listener(br#"{"socket":"127.0.0.1:7199"}"#);
    let document = fixtures::with(&document, br#""components":[]"#, br#""components":["clients"]"#);
    let mut service =
        crate::startup(&document, &fixtures::files(&document), None, &fixtures::seeds(), None, None).expect("startup");
    service.clock(skein_lib::Time::ZERO, skein_lib::Wall::EPOCH);
    let engine = fixtures::engine(&mut service);
    let clients = engine.clients.as_mut().expect("clients configured");
    clients.iterate(
        skein_lib::Time::ZERO,
        skein_lib::Wall::EPOCH,
        &mut engine.events,
        &engine.env.limits.connector,
        engine.env.limits.engine.documents.rows,
        &mut engine.accounts,
    );
    let Some(skein_io::Request::Listen { addr, .. }) = clients.io.pop() else { panic!("listener requested") };
    assert_eq!(addr, skein_io::Addr::Ip(::core::net::SocketAddr::new(::core::net::IpAddr::from([127, 0, 0, 1]), PORT)));
}

#[test]
fn the_test_service_refuses_clients_provider_because_it_serves_no_provider_routes() {
    let document = fixtures::with(&fixtures::engine_document(), br#""clients": {"#, br#""clients":{"provider":{"key":"provider.pem","clients":[{"id":"app","secret":"app.secret","redirect_uri":"https://app.example.com/cb"}],"addresses":[]},"#);
    let found = crate::startup::parse(&document).expect_err("no provider routes");
    assert_eq!(
        found.problems.as_slice(),
        &[jig_protocol_config::Problem {
            path: Path::root().member(b"engine").member(b"clients").member(b"provider"),
            what: What::Form
        }]
    );
}

#[test]
fn reference_workers_still_require_agent_and_limits_by_name() {
    for (name, member) in [
        (
            b"agent".as_slice(),
            br#""agent":{"program":"agent-program","configuration":"agent.json","arguments":["agent"]},"#.as_slice(),
        ),
        (
            b"limits".as_slice(),
            br#""limits":{"profile":"standard","overrides":{"hub.slots":1,"hub.run_calls":1,"hub.turns":1}},"#
                .as_slice(),
        ),
    ] {
        let input = fixtures::with(fixtures::WORKER_DOCUMENT, member, b"");
        let found = crate::named(&input).expect_err("member required by reference worker");
        assert_eq!(found.problems.len(), 1);
        let got = found.problems.get(0).expect("missing member");
        assert_eq!(got.path, Path::root().member(b"workers").child(Segment::Index(0)).member(name));
        assert_eq!(got.what, What::Missing);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "compare complete admitted service snapshots and initial submissions")]
fn a_prepared_document_builds_the_same_admitted_service_as_fresh_startup() {
    let document = fixtures::combined_document();
    let files = fixtures::combined_files(&document);
    let prepared = crate::prepare(&document).expect("prepared document");
    let mut fresh = crate::startup(
        &document,
        &files,
        Some(&fixtures::agent()),
        &fixtures::seeds(),
        None,
        Some(fixtures::worker_runtime()),
    )
    .expect("fresh service");
    let mut cached = prepared
        .startup(&files, Some(&fixtures::agent()), &fixtures::seeds(), None, Some(fixtures::worker_runtime()))
        .expect("prepared service");
    let configuration = |service: &crate::Service| {
        let engine = service.engine.as_ref().expect("engine");
        let workers = engine.workers.as_ref().expect("engine workers");
        format!(
            "{:?} {:?} {:?} {:?} {:?}",
            service.io_env.limits,
            engine.env.limits,
            engine.domain,
            workers.host.component.full_schema(),
            service.workers
        )
    };
    assert_eq!(configuration(&cached), configuration(&fresh));
    // A reader owns its components; shutting it down cannot change the next startup.
    cached.shutdown();
    let mut cached = prepared
        .startup(&files, Some(&fixtures::agent()), &fixtures::seeds(), None, Some(fixtures::worker_runtime()))
        .expect("another prepared service");
    crate::iterate(&mut fresh, skein_lib::Time::ZERO, skein_lib::Wall::EPOCH);
    crate::iterate(&mut cached, skein_lib::Time::ZERO, skein_lib::Wall::EPOCH);
    assert_eq!(configuration(&cached), configuration(&fresh));
    assert_eq!(format!("{:?}", cached.submissions), format!("{:?}", fresh.submissions));
}
