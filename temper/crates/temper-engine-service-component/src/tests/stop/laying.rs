//! The final playground commit and restart on a memory machine.
#![expect(clippy::disallowed_methods, reason = "ordinary test diagnostics and assertions")]
use super::fixtures::{self, directory::Directory};
use crate::{End, Laid, Lay, Note, PlaceIo, Service};
use jig_domain_core::{self as core, CoreKey, CoreRecord, people};
use jig_protocol_store::{self as store, Event};
use skein_lib::{Duration, Env, List, ReplyTo, Secret, Time, Token, Wall, sha256};
use std::time::Instant;
use temper_engine_domain as root;
use temper_engine_domain_forge as forge;
use temper_fake::{laid, whiteboard};

const NOW: Time = Time::from_nanos(1);
const WALL: Wall = Wall::from_nanos(Duration::from_secs(3600).as_nanos());
const PORT: u16 = 4568;
const PASSES: u32 = 10_000; // Directory operations run to a quiescent terminal.
const DEMO_KEY: &[u8] = b"scripted fixture key";

fn settings(screenplay: &whiteboard::Screenplay) -> crate::settings::Engine {
    let mut settings = fixtures::engine();
    settings.welcome_without_box = true;
    let stock = crate::limits::stock();
    let (jig, temper) = crate::limits::base(stock.live_goals, stock.tool_payload, temper_service_core::derived::STOCK)
        .expect("stock box limits");
    settings.jig.limits = jig;
    settings.jig.limits.core.people.act_grants = 1;
    settings.limits = temper;
    settings.jig.owners[0].project = people::DEPLOYMENT;
    settings.jig.projects = Box::new([]);
    settings.jig.acts = Box::new([people::ActGrant {
        connector: settings.jig.connectors[0],
        may: Box::new([people::ActKind::RemoveProject, people::ActKind::RemoveAccount]),
    }]);
    settings.demo = Some(crate::settings::Demo {
        provider: 1,
        key_file: b"demo/llm.key".as_slice().into(),
        story: screenplay.story().clone(),
        cues: Box::new([]),
        wait_for_arrival: false,
    });
    fixtures::fill_files(&mut settings);
    settings
}

fn service(screenplay: &whiteboard::Screenplay, disk: &Directory) -> Service {
    let mut service = Service::engine(settings(screenplay), &fixtures::seeds(), None, List::with_capacity(0))
        .expect("service on the fake machine");
    disk.adopt(&mut service.engine.as_mut().expect("engine").store);
    service
}

fn turn(service: &mut Service, disk: &mut Directory) {
    disk.full_turn_at(service, NOW, WALL);
}

fn open(service: &mut Service, disk: &mut Directory) -> bool {
    for _ in 0..PASSES {
        turn(service, disk);
        if service.engine_domain().is_some_and(root::Domain::ready) {
            return true;
        }
        if service.end().is_some() {
            break;
        }
    }
    false
}

fn sign_owner(service: &mut Service, disk: &mut Directory) {
    let engine = service.engine.as_mut().expect("engine");
    let previous = engine.domain.deployment().commits;
    engine.step(root::Event::Party(root::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(91)),
        identity: people::Identity {
            key: people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
            login: b"deployment-owner".as_slice().into(),
            name: b"Owner".as_slice().into(),
        },
    }));
    for _ in 0..PASSES {
        turn(service, disk);
        let engine = service.engine.as_ref().expect("engine");
        if engine.domain.deployment().commits > previous && engine.domain.quiescent() {
            return;
        }
    }
    panic!("fixture owner signs in");
}

fn starting(screenplay: &whiteboard::Screenplay, disk: &mut Directory) -> (Service, Instant) {
    let mut service = service(screenplay, disk);
    open(&mut service, disk).then_some(()).expect("first start opens");
    sign_owner(&mut service, disk);
    let engine = service.engine.as_mut().expect("engine");
    let _later = engine.store.secrets(
        Token::new(117),
        store::Secrets::Carry { kind: store::CarriedKind::Key, value: Secret::new(Box::from(DEMO_KEY)) },
    );
    let mut carried = None;
    for _ in 0..PASSES {
        disk.io(&mut engine.store);
        for _ in 0..engine.store.host.above.len() {
            let event = engine.store.host.above.pop().unwrap();
            if let Event::Carried { number, .. } = event {
                carried = Some(number);
            } else {
                engine.store.host.above.push(event);
            }
        }
        if carried.is_some() {
            break;
        }
    }
    let number = carried.expect("carried fixture key");
    engine.step(root::Event::Party(root::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(118)),
        sign_in: 1,
        key: [118; 16],
        digest: [118; 32],
        scope: people::ApplicationScope::Deployment,
        request: root::Application::Forge(forge::Ask::StartPlayground),
        carried: Some(core::Carried { number, digest: sha256::digest(DEMO_KEY) }),
    }));
    for _ in 0..PASSES {
        let before = Instant::now();
        drive_start(&mut service, disk);
        let engine = service.engine.as_mut().expect("engine");
        if let Some(crate::lay_stop::Laying::Reading { .. } | crate::lay_stop::Laying::Offered(_)) =
            engine.drain.as_ref().and_then(|drain| drain.laying.as_ref())
        {
            return (service, before);
        }
        if service.end().is_some() {
            break;
        }
    }
    let engine = service.engine.as_mut().expect("engine");
    panic!(
        "root asks to lay and drains: end={:?}, row={:?}, request={:?}, drain={:?}, notes={:?}",
        engine.end,
        engine.domain.playground(),
        engine.domain.forge().playground_request(),
        engine.drain.is_some(),
        engine.notes
    );
}

fn client_start(service: &mut Service, disk: &mut Directory) -> (skein_sim::Pid, skein_io::kernel::Fd) {
    use jig_client_protocol_wire::{self as j, Record as _};
    use temper_client_protocol_wire::{self as wire, v1 as w};
    const SIGN_IN: u64 = 1; // The deployment owner's first sign-in.
    const KEEP: Token = Token::new(117);
    let credential = skein_lib::bytes::concat(&[&SIGN_IN.to_be_bytes(), &[41; 32]]);
    sign_owner(service, disk);
    let engine = service.engine.as_mut().expect("engine");
    engine.store.host.ask(store::Request::Secrets {
        owner: KEEP,
        request: store::Secrets::Keep {
            owner: store::SecretOwner::SignIn,
            number: SIGN_IN,
            value: store::SecretValue::Digest { expiry: u64::MAX, digest: sha256::digest(&credential) },
        },
    });
    let mut kept = false;
    for _ in 0..PASSES {
        disk.io(&mut engine.store);
        for _ in 0..engine.store.host.above.len() {
            let event = engine.store.host.above.pop().unwrap();
            if let Event::Kept { owner: KEEP } = event {
                kept = true;
            } else {
                engine.store.host.above.push(event);
            }
        }
        if kept {
            break;
        }
    }
    assert!(kept, "fixture credential kept");
    let limits = &engine.clients.env.limits.wire;
    let request = wire::requesting(&w::Requesting { request: w::Request::StartPlayground });
    let body = j::Keyed {
        key: [118; 16],
        owner: j::Owner::Family(j::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        request: j::FamilyRequest { scope: j::Scope::Deployment, record: request }.encode(limits).unwrap(),
        value: None,
    }
    .encode(limits)
    .unwrap();
    let bearer = fixtures::http::bearer(&credential);
    let length = skein_lib::Decimal::of(skein_lib::len_u64(body.len()));
    let request = skein_lib::bytes::concat(&[
        b"POST /jig/v1/request HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nContent-Type: application/octet-stream\r\n",
        b"Authorization: Bearer ",
        &bearer,
        b"\r\nContent-Length: ",
        length.as_bytes(),
        b"\r\n\r\n",
        &body,
    ]);
    let (peer, fd) = disk.idle_client();
    disk.send_client(peer, fd, request);
    for _ in 0..PASSES {
        turn(service, disk);
        if let Some(read) = service.take_handover_read() {
            assert_eq!(read.forge, 0, "the start reads the demo key");
            service.handover_read(read.forge, read.run, Ok(Some(Secret::new(Box::from(DEMO_KEY)))));
            return (peer, fd);
        }
    }
    panic!("the client's start asks for the demo key");
}

fn drive_start(service: &mut Service, disk: &mut Directory) {
    turn(service, disk);
    let engine = service.engine.as_mut().expect("engine");
    while let Some(step) = engine.take_place_io() {
        respond_place(engine, step);
    }
}

fn respond_place(engine: &mut crate::Engine, step: PlaceIo) {
    match step {
        PlaceIo::Choose { request, .. } => engine.place_port(request, Some(PORT)),
        PlaceIo::Write { forge, setup, .. } => engine.place_file(forge, Ok(*setup)),
        PlaceIo::Read { .. } => panic!("no previously kept place"),
    }
}

fn offered(service: &mut Service, disk: &mut Directory) -> Lay {
    for _ in 0..PASSES {
        if let Some(lay) = service.take_lay() {
            return lay;
        }
        drive_start(service, disk);
    }
    panic!("drained service offers its durable header: {:?}", service.pending(NOW));
}

fn finish(service: &mut Service, disk: &mut Directory) {
    for _ in 0..PASSES {
        if service.end().is_some() {
            return;
        }
        turn(service, disk);
    }
}

fn seeded(
    screenplay: &whiteboard::Screenplay,
) -> (skein_fake_forge_domain::Domain, Env<skein_fake_forge_domain::Config>) {
    let doc = screenplay.forge(([127, 0, 0, 1], PORT).into(), b"/whiteboard/admin-token").expect("forge document");
    let (domain, limits) = doc.seed_domain(55);
    (domain, Env { now: NOW, wall: WALL, limits })
}

fn answer(screenplay: &whiteboard::Screenplay, lay: Lay) -> Laid {
    let (mut forge, env) = seeded(screenplay);
    laid::playground(&mut forge, &env, &lay.deployment, *lay.site, lay.now).expect("Whiteboard lays")
}

fn header(service: &mut Service) -> root::Deployment {
    let Some(core::Record::Core(CoreRecord::Deployment(header))) =
        fixtures::get(service, core::Key::Core(CoreKey::Deployment))
    else {
        panic!("durable header");
    };
    header
}

fn opened(service: &mut Service, disk: &mut Directory) -> Event {
    let store = &mut service.engine.as_mut().expect("engine").store;
    for _ in 0..PASSES {
        disk.io(store);
        if let Some(event) = store.host.above.pop() {
            return event;
        }
    }
    panic!("store reopened");
}

fn reopen(mut service: Service, screenplay: &whiteboard::Screenplay, disk: &mut Directory) -> Service {
    disk.reopen(&mut service.engine.as_mut().expect("stopped engine").store);
    self::service(screenplay, disk)
}

#[test]
fn a_connected_start_lays_once_and_restarts_without_a_timeout() {
    let screenplay = whiteboard::load().expect("Whiteboard");
    let mut disk = Directory::new();
    let mut service = service(&screenplay, &disk);
    assert!(open(&mut service, &mut disk));
    let (peer, fd) = client_start(&mut service, &mut disk);
    disk.submit_client_read(peer, fd);
    let lay = offered(&mut service, &mut disk);
    assert_eq!(disk.take_client_read(peer).as_deref(), Some(b"".as_slice()), "the service closed the socket");
    let previous = lay.deployment;
    assert_eq!(header(&mut service), previous);
    assert!(service.take_lay().is_none());
    let landed = answer(&screenplay, lay);
    let next = previous.commits + 1;
    let moved = root::Deployment { commits: next, ..landed.deployment };
    assert!(previous.tasks < moved.tasks);
    service.lay(Ok(landed));
    // Take the real store terminal out of the service's route. Even when all
    // its children are idle it must not close until it has taken this answer.
    let engine = service.engine.as_mut().unwrap();
    for _ in 0..PASSES {
        disk.io(&mut engine.store);
        if !engine.store.host.above.is_empty() {
            break;
        }
    }
    let committed = engine.store.host.above.pop().expect("final commit answered");
    let Event::Committed { number, .. } = &committed else { panic!("final commit: {committed:?}") };
    assert_eq!(*number, next);
    let mut after = List::with_capacity(engine.store.host.above.len());
    while let Some(event) = engine.store.host.above.pop() {
        after.push(event).unwrap();
    }
    crate::stop::advance(engine);
    assert!(!engine.store.host.closing());
    engine.store.host.above.push(committed);
    for event in after.into_boxed() {
        engine.store.host.above.push(event);
    }
    finish(&mut service, &mut disk);
    assert_eq!(service.end(), Some(&End::Laid));
    assert!(service.engine.as_ref().unwrap().store.closed());
    let mut restarted = reopen(service, &screenplay, &mut disk);
    let opened = opened(&mut restarted, &mut disk);
    let Event::Opened { last, .. } = &opened else { panic!("laid store: {opened:?}") };
    assert_eq!(*last, next);
    assert_eq!(header(&mut restarted), moved);
    restarted.engine.as_mut().unwrap().store.host.above.push(opened);
    assert!(open(&mut restarted, &mut disk), "{:?}", restarted.end());
    assert_eq!(restarted.engine_domain().unwrap().playground().unwrap().state, forge::PlaygroundState::Laid);
}

#[test]
fn a_host_refusal_commits_nothing_and_restart_resets_the_starting_row() {
    let screenplay = whiteboard::load().expect("Whiteboard");
    let mut disk = Directory::new();
    let (mut service, _) = starting(&screenplay, &mut disk);
    let lay = offered(&mut service, &mut disk);
    let previous = lay.deployment;
    let why = temper_fake::Refusal { path: jig_protocol_config::Path::root(), words: b"fixture refusal" };
    service.lay(Err(why.clone()));
    finish(&mut service, &mut disk);
    assert_eq!(service.end(), Some(&End::Laid));
    assert!(service.notes().iter().any(|note| *note == Note::LayRefused { why: why.clone() }));
    let mut restarted = reopen(service, &screenplay, &mut disk);
    let opened = opened(&mut restarted, &mut disk);
    let Event::Opened { last, .. } = &opened else { panic!("unlaid store: {opened:?}") };
    assert_eq!(*last, previous.commits);
    assert_eq!(header(&mut restarted), previous);
    restarted.engine.as_mut().unwrap().store.host.above.push(opened);
    assert!(open(&mut restarted, &mut disk), "{:?}", restarted.end());
    for _ in 0..PASSES {
        turn(&mut restarted, &mut disk);
        let engine = restarted.engine.as_mut().unwrap();
        // The recovered fake is removed, never started.
        if let Some(PlaceIo::Read { forge, .. }) = engine.take_place_io() {
            engine.place_file(forge, Err(b"fixture has no kept setup file".as_slice().into()));
        }
        if engine.domain.playground().is_none() {
            break;
        }
    }
    assert!(restarted.engine_domain().unwrap().playground().is_none());
}

#[test]
#[expect(clippy::print_stderr, clippy::use_debug, reason = "the ignored diagnostic reports elapsed times by layer")]
#[ignore = "diagnostic timings of laying and reopening Whiteboard"]
fn whiteboard_service_laying_timing() {
    let screenplay = whiteboard::load().expect("Whiteboard");
    let mut disk = Directory::new();
    let (mut service, reading) = starting(&screenplay, &mut disk);
    let lay = offered(&mut service, &mut disk);
    eprintln!("header read: {:?}", reading.elapsed());
    let (mut forge, env) = seeded(&screenplay);
    let mut laying = laid::Playground::new(lay.deployment, *lay.site, lay.now);
    while let Some(layer) = laying.layer() {
        let start = Instant::now();
        let result = laying.advance(&mut forge, &env).expect("lay Whiteboard");
        eprintln!("{layer:?}: {:?}", start.elapsed());
        if let Some(result) = result {
            let start = Instant::now();
            service.lay(Ok(result));
            for _ in 0..PASSES {
                if service.engine.as_ref().is_some_and(crate::lay_stop::finished) {
                    break;
                }
                turn(&mut service, &mut disk);
            }
            eprintln!("commit until durable: {:?}", start.elapsed());
        }
    }
    finish(&mut service, &mut disk);
    let mut restarted = reopen(service, &screenplay, &mut disk);
    let start = Instant::now();
    let _opened = open(&mut restarted, &mut disk);
    eprintln!("root restart until open: {:?}", start.elapsed());
}
