#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "test scans captured diagnostics and inspects closed event variants"
)]
//! A managed Forgejo's paste is played through Reconcile and Create, then kept; a person's adoption asks its access.
use super::create_tests::{BOT, Forge, Player, connected};
use super::*;
use crate::setup::lifecycle;
use jig_protocol_store::{SecretOwner, Secrets};
use reconcile::{Stage, Why};
use skein_forge_setup::item::Item as I;

// What the plans do on the forge (the paste's admin and bot checks, the organization made for the verified admin, the
// starter commit, a repository's grant and hook) is skein's: skein-forge-setup's reconcile, create and adopt tests
// and skein/tests/forge/setup's reconcile, create, access and hooks stories. temper's part, tested here, is the plan
// it asks for, what it answers the plan's reads with, what it keeps from the plan's writes, and what it does at the
// plan's Done or Stop: the records, the erase of the paste, the row's states, the access the connection starts from.
const ADMIN: &[u8] = b"admin-token-placeholder-0123";
/// The subject of a managed forge's admin stops, as its Given names the admin.
const ADMIN_NAME: &[u8] = b"admin";
const TURN_NANOS: u64 = Duration::from_millis(1).as_nanos();
// The shared host settles within 20,000 turns; no real time passes.
const TURNS: u32 = 20_000;

fn config() -> fixtures::ConfiguredEngine {
    let mut config = local_config(true, false);
    let entry = &mut config.setup[0];
    entry.entry.mode = temper_forge_setup::setup::Mode::Managed { admin_token: None };
    entry.entry.directory = Box::new([]);
    entry.handover = None;
    config.identities[0].login = Box::new([]);
    config
}
fn store() -> crate::store::Store {
    store_for(BOT)
}
fn store_for(user: u64) -> crate::store::Store {
    let mut store = fixtures::records_store();
    for (item, bytes) in [(Item::ApiToken, b"test-api".as_slice()), (Item::GitToken, b"test-git")] {
        kept_record(&mut store, 1, item, bytes);
    }
    kept_record(&mut store, 1, Item::User, &user.to_le_bytes());
    store
}
/// A restored managed forge, its plans played by the test.
fn service() -> crate::Service {
    let mut service = local_service(config(), store());
    Plays::script(&mut service);
    restore_local(&mut service);
    // Fresh managed records offer Connect instead of staging a handover.
    assert_eq!(service.engine.as_ref().unwrap().domain.forge_connection(1), domain::Connection::NotConnected);
    service
}
fn bundle(item: u16, bytes: &[u8]) -> Secret {
    let value = match item {
        1 => temper_client_domain_forge::forge::forges::pasted_admin_token(bytes),
        _ => records::encode_pasted(&[(item, bytes)]).ok(),
    };
    match value {
        Some(value) => value,
        None => Secret::new(Box::from([0])),
    }
}
fn first(label: &[u8]) -> domain::FirstAsk {
    domain::FirstAsk { org: b"work".as_slice().into(), repository: b"hello".as_slice().into(), label: label.into() }
}
fn ask(service: &mut crate::Service, value: Secret, first: Option<domain::FirstAsk>) {
    let engine = service.engine.as_mut().unwrap();
    let digest = skein_lib::sha256::digest(value.expose());
    engine.store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, value));
    assert!(
        (match engine.store.host.above.pop() {
            Some(StoreEvent::Carried { number: found, .. }) => found == records::CARRIED,
            _ => false,
        })
    );
    engine.step(root::Event::Forge(Box::new(domain::Event::Application {
        role: Some(jig_domain_people::Role::Owner),
        carried: Some(jig_domain_core::Carried { number: records::CARRIED, digest }),
        request: Token::new(90),
        token: Token::new(91),
        retention: Duration::from_secs(60),
        ask: domain::Ask::Connect { forge: domain::Making::Kept(1), how: domain::How::ForgejoAdmin { first } },
    })));
}
fn scan(engine: &crate::engine::Engine) {
    for note in &engine.notes {
        assert!(!contains(alloc::format!("{note:?}").as_bytes(), ADMIN));
    }
    for event in &engine.events {
        assert!(!contains(alloc::format!("{event:?}").as_bytes(), ADMIN));
    }
    for answer in &engine.setup.answers {
        assert!(!contains(alloc::format!("{answer:?}").as_bytes(), ADMIN));
    }
    assert!(!contains(alloc::format!("{:?}", engine.domain.forges()).as_bytes(), ADMIN));
    for (_, plan) in &engine.setup.staged {
        assert!(
            !(match plan {
                host::Plan::TakeOver { .. } => true,
                _ => false,
            })
        );
    }
    for (_, run) in engine.setup.core.runs() {
        assert_ne!(run.kind, Kind::LocalTakeOver);
    }
}

fn root_idle(engine: &crate::engine::Engine) -> bool {
    engine.events.is_empty()
        && engine.requests.is_empty()
        && engine.store.host.above.is_empty()
        && engine.store.routed.is_empty()
        && engine.domain.commits_in_flight() == 0
        && engine.domain.backlog() == 0
}
/// The root's immediate work: the engine's passes until nothing is left for it.
fn pump(service: &mut crate::Service) {
    let engine = service.engine.as_mut().unwrap();
    for _ in 0_u32..16 {
        scan(engine);
        while engine.setup.answers.pop().is_some() {}
        while engine.notes.pop().is_some() {}
        engine.env.now = engine.env.now.checked_add(Duration::from_millis(1)).unwrap();
        crate::engine::iterate(engine, engine.env.now, Wall::EPOCH);
        if root_idle(engine) {
            scan(engine);
            return;
        }
    }
    panic!(
        "the root did not drain its immediate work: events {:?} requests {:?} store {:?} routed {:?} commits {} backlog {}",
        engine.events,
        engine.requests,
        engine.store.host.above,
        engine.store.routed,
        engine.domain.commits_in_flight(),
        engine.domain.backlog()
    );
}
/// Ends a plan as its plan does, and the root takes what the end asks of it.
fn end(service: &mut crate::Service, event: host::Event) {
    Plays::end(service, event);
    scan(service.engine.as_ref().unwrap());
    pump(service);
}
fn done(run: Token) -> host::Event {
    host::Event::Done { run, outcome: reconcile::Outcome::Nothing }
}
fn created(run: Token) -> host::Event {
    created_as(run, 1)
}
fn created_as(run: Token, id: u64) -> host::Event {
    host::Event::Done {
        run,
        outcome: reconcile::Outcome::Created {
            id: core::num::NonZeroU64::new(id).unwrap(),
            branch: b"main".as_slice().into(),
        },
    }
}
fn stop(run: Token, step: Stage, subject: &[u8], why: Why) -> host::Event {
    host::Event::Stop { run, failure: reconcile::Failure { forge: 1, step, subject: subject.into(), why } }
}
/// Settles what the end of the plays leaves to the root, the store and the forge component, with the connection
/// answered once it starts; every plan started meanwhile ends `Done` and is returned for the test to refuse.
fn settle(service: &mut crate::Service, connect: bool) -> Player {
    let mut player = Player::new();
    let mut answered = false;
    for _ in 0..TURNS {
        player.turn(service);
        let engine = service.engine.as_mut().unwrap();
        scan(engine);
        while engine.setup.answers.pop().is_some() {}
        // The connection started during the plays' end, before this player could see it begin.
        if connect && !answered && !engine.forge.starts.is_empty() {
            engine.forge.above.push(skein_forge_connection::Event::Connected { forge: 1 });
            answered = true;
        }
        if engine.setup.no_callers()
            && engine.setup.core.runs().is_empty()
            && engine.store.erases > 0
            && (!connect || connected(engine))
        {
            return player;
        }
    }
    let engine = service.engine.as_ref().unwrap();
    panic!("admin connect did not settle: {:?}, runs {:?}", engine.domain.forges(), engine.setup.core.runs());
}
/// The forge component answers the connection a plan's end has started.
fn connection_answered(service: &mut crate::Service) {
    let engine = service.engine.as_mut().unwrap();
    assert!(!engine.forge.starts.is_empty(), "the end of the plan starts the connection");
    engine.forge.above.push(skein_forge_connection::Event::Connected { forge: 1 });
}
/// The Reconcile an admin's Connect starts: it reads the pasted token, never a kept record, and keeps nothing.
fn reconcile(service: &mut crate::Service) -> Token {
    pump(service);
    let (run, plan) = Plays::next(service);
    assert_eq!(plan, host::Plan::Reconcile { forge: 1, adopted: Box::new([]) });
    assert_eq!(Plays::read(service, run, I::AdminToken).unwrap().expose(), ADMIN);
    assert_ne!(admin_record(service), Some(ADMIN), "Reconcile alone cannot keep the admin token");
    run
}
/// The Create the first repository asks for once the Reconcile is done and its Origin kept: the starter at the
/// label, and the paste read again, never a kept record.
fn create(service: &mut crate::Service, label: &[u8]) -> Token {
    let (run, plan) = Plays::next(service);
    let host::Plan::Create { forge: 1, org, repository, files } = plan else { panic!("a Create: {plan:?}") };
    assert_eq!((org.as_ref(), repository.as_ref()), (b"work".as_slice(), b"hello".as_slice()));
    let starter = host::File {
        path: temper_forge_setup::STARTER_PATH.into(),
        content: temper_forge_setup::starter_workflow(label).unwrap(),
    };
    assert_eq!(files.as_ref(), &[starter]);
    assert_eq!(service.engine.as_ref().unwrap().setup.core.runs().get(&run).unwrap().kind, Kind::AdminCreate);
    assert_eq!(Plays::read(service, run, I::AdminToken).unwrap().expose(), ADMIN);
    assert!(Plays::read(service, run, I::Pasted).is_none());
    assert_ne!(admin_record(service), Some(ADMIN), "Create alone cannot keep the admin token");
    run
}
fn given(service: &crate::Service) -> &skein_forge_setup::given::Given {
    let host::Kind::Forgejo(given) = &service.engine.as_ref().unwrap().setup.served.get(&1).unwrap().kind else {
        panic!("Forgejo")
    };
    given
}
fn admin_record(service: &crate::Service) -> Option<&[u8]> {
    service.engine.as_ref().unwrap().forge_records.rows.forge(1)?.get(Item::AdminToken).ok()
}

fn erased(service: &mut crate::Service, connected: bool) {
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.setup.no_callers());
    assert!(engine.setup.core.runs().is_empty());
    assert_eq!(engine.store.erases, 1);
    assert!(
        (match engine
            .store
            .secrets(Token::new(902), Secrets::Get { owner: SecretOwner::Application, number: records::CARRIED })
        {
            Some(StoreEvent::Secret { value: None, .. }) => true,
            _ => false,
        })
    );
    let Some(StoreEvent::SecretsLoaded { rows, .. }) =
        engine.store.secrets(Token::new(903), Secrets::Load { owner: SecretOwner::Application, after: None })
    else {
        panic!("store rows")
    };
    for row in rows {
        let jig_protocol_store::SecretValue::Application(value) = row.value else { panic!("application row") };
        if row.number == records::number(1, Item::AdminToken) && connected {
            assert!(contains(value.expose(), ADMIN));
        } else {
            assert!(!contains(value.expose(), ADMIN));
        }
    }
    if !connected {
        assert!(admin_record(service).is_none());
        assert_eq!(service.engine.as_ref().unwrap().domain.forge_connection(1), domain::Connection::NotConnected);
    }
}

// Keep the complete service fixture off the restart story's stack.
fn boxed_admin_service() -> Box<crate::Service> {
    Box::new(service())
}
fn boxed_restarted_service(store: crate::store::Store) -> Box<crate::Service> {
    Box::new(local_service(config(), store))
}
#[test]
fn admin_paste_reconciles_creates_with_its_label_then_keeps_and_restarts_from_records() {
    let mut service = boxed_admin_service();
    ask(&mut service, bundle(1, ADMIN), Some(first(b"docker_1.x-y")));
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let run = create(&mut service, b"docker_1.x-y");
    // The label is the runner the starter the plan commits asks for.
    assert!(contains(&temper_forge_setup::starter_workflow(b"docker_1.x-y").unwrap(), b"runs-on: docker_1.x-y\n"));
    end(&mut service, created(run));
    let player = settle(&mut service, true);
    assert!(player.plans.is_empty(), "no further plan: {:?}", player.plans);
    assert_eq!(admin_record(&service), Some(ADMIN));
    erased(&mut service, true);
    let engine = service.engine.as_ref().unwrap();
    assert!(connected(engine));
    assert_eq!(engine.domain.forges().rows[0].first.as_ref().unwrap().state, domain::FirstState::Made { id: 1 });
    assert!(engine.domain.forges().rows[0].admin);
    assert_eq!(engine.domain.forges().rows[0].first.as_ref().unwrap().label.as_ref(), b"docker_1.x-y");
    assert!(given(&service).listener.is_none(), "no listener, so the plans make no hook");
    restart_admin_service(service);
}

// Keep extraction of the boxed engine's store off the first construction's frame.
fn restart_admin_service(mut service: Box<crate::Service>) {
    service.engine.as_mut().unwrap().forge.down(skein_forge_connection::Request::Close);
    let store = service.engine.take().unwrap().store;
    let mut restarted = boxed_restarted_service(store);
    Plays::script(&mut restarted);
    restore_local(&mut restarted);
    // Records alone: the kept admin token is read, and the first repository is never made again.
    let (run, plan) = Plays::next(&mut restarted);
    assert_eq!(plan, host::Plan::Reconcile { forge: 1, adopted: Box::new([]) });
    assert_eq!(Plays::read(&mut restarted, run, I::AdminToken).unwrap().expose(), ADMIN);
    Plays::end(&mut restarted, done(run));
    connection_answered(&mut restarted);
    let mut player = Player::new();
    player.settle(&mut restarted);
    let engine = restarted.engine.as_ref().unwrap();
    assert!(connected(engine));
    assert!(engine.setup.no_callers());
    assert!(engine.domain.forges().rows[0].first.is_none(), "restart never repeats Create");
    assert!(player.created().is_empty(), "no Create after restart: {:?}", player.plans);
}
#[test]
fn admin_connect_without_first_keeps_after_reconcile_and_connects() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), None);
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let player = settle(&mut service, true);
    assert!(player.plans.is_empty(), "no Create without a first repository: {:?}", player.plans);
    assert_eq!(admin_record(&service), Some(ADMIN));
    erased(&mut service, true);
}
#[test]
fn bad_admin_bundle_erases_without_keeping_a_token() {
    for value in [bundle(11, ADMIN), bundle(1, b""), Secret::new(ADMIN.into())] {
        let mut service = service();
        ask(&mut service, value, None);
        pump(&mut service);
        let player = settle(&mut service, false);
        assert!(player.plans.is_empty(), "a bad paste starts no plan: {:?}", player.plans);
        erased(&mut service, false);
    }
}
#[test]
fn refused_admin_token_erases_without_keeping_it() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), None);
    let run = reconcile(&mut service);
    end(&mut service, stop(run, Stage::Admin, ADMIN_NAME, Why::Refused(401)));
    settle(&mut service, false);
    erased(&mut service, false);
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forges().rows[0].ended_stop,
        Some(domain::AdminStop::Refused { status: 401, stage: domain::SetupStage::Admin })
    );
    assert!(contains(
        service.engine.as_ref().unwrap().domain.forges().rows[0].ended.as_ref().unwrap(),
        b"Refused(401)"
    ));
}
#[test]
fn not_admin_erases_without_keeping_the_token() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), None);
    let run = reconcile(&mut service);
    end(&mut service, stop(run, Stage::Admin, ADMIN_NAME, Why::NotAdmin));
    settle(&mut service, false);
    erased(&mut service, false);
    assert_eq!(service.engine.as_ref().unwrap().domain.forges().rows[0].ended_stop, Some(domain::AdminStop::NotAdmin));
    assert!(contains(service.engine.as_ref().unwrap().domain.forges().rows[0].ended.as_ref().unwrap(), b"NotAdmin"));
}
#[test]
fn unmarked_bot_erases_without_keeping_the_token() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), None);
    let run = reconcile(&mut service);
    end(&mut service, stop(run, Stage::Bot, b"temper", Why::Unmarked));
    settle(&mut service, false);
    erased(&mut service, false);
    assert_eq!(service.engine.as_ref().unwrap().domain.forges().rows[0].ended_stop, Some(domain::AdminStop::Unmarked));
    assert!(contains(service.engine.as_ref().unwrap().domain.forges().rows[0].ended.as_ref().unwrap(), b"Unmarked"));
}
#[test]
fn create_file_stop_marks_first_failed_and_erases_without_keeping_the_token() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), Some(first(b"docker")));
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let run = create(&mut service, b"docker");
    end(&mut service, stop(run, Stage::File, temper_forge_setup::STARTER_PATH, Why::Refused(413)));
    settle(&mut service, false);
    erased(&mut service, false);
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forges().rows[0].ended_stop,
        Some(domain::AdminStop::Refused { status: 413, stage: domain::SetupStage::File })
    );
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forges().rows[0].first.as_ref().unwrap().state,
        domain::FirstState::Failed { step: domain::CreateStep::File }
    );
}
#[test]
fn restart_without_an_admin_record_offers_connect_and_sweeps_a_crashed_carry() {
    let mut store = store();
    store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, bundle(1, ADMIN)));
    assert!(
        (match store.host.above.pop() {
            Some(StoreEvent::Carried { number: found, .. }) => found == records::CARRIED,
            _ => false,
        })
    );
    let mut service = local_service(config(), store);
    restore_local(&mut service);
    erased(&mut service, false);
}

#[test]
fn both_admin_plans_read_the_paste_even_with_different_records_and_adoptions() {
    let mut service = service();
    let engine = service.engine.as_mut().unwrap();
    row_placeholder(engine);
    engine
        .setup
        .lifecycle
        .adoptions
        .insert(
            1,
            lifecycle::Adoption {
                next: core::num::NonZeroU64::new(1).unwrap(),
                repositories: 1,
                files: Some(lifecycle::AdoptionFiles {
                    admin_token: Secret::new(b"different-adoption-token".as_slice().into()),
                    access: skein_forge_connection::Access {
                        credential: skein_forge::credential::Credential::Token(Secret::new(
                            b"different-api-token".as_slice().into(),
                        )),
                        user: 3,
                        webhook_secret: None,
                    },
                }),
            },
        )
        .unwrap();
    let carried = {
        let value = bundle(1, ADMIN);
        let digest = skein_lib::sha256::digest(value.expose());
        engine.store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, value));
        assert!(
            (match engine.store.host.above.pop() {
                Some(StoreEvent::Carried { number: found, .. }) => found == records::CARRIED,
                _ => false,
            })
        );
        jig_domain_core::Carried { number: records::CARRIED, digest }
    };
    public::admin_connect(engine, 1, Token::new(90), Some(first(b"docker")), carried);
    let run = *engine.setup.core.runs().first().unwrap().0;
    for kind in [Kind::AdminReconcile, Kind::AdminCreate] {
        engine.setup.core.runs_mut().get_mut(&run).unwrap().kind = kind;
        let value = read_item(engine, run, 1, skein_forge_setup::item::Item::AdminToken).unwrap();
        assert_eq!(value.expose(), ADMIN);
        assert!(read_item(engine, run, 1, skein_forge_setup::item::Item::Pasted).is_none());
    }
}
fn row_placeholder(engine: &mut crate::engine::Engine) {
    engine.forge_records.rows.push(
        records::number(1, Item::AdminToken),
        Secret::new(records::encode(Item::AdminToken, b"different-record-token").unwrap().into_boxed_slice()),
        4096,
    );
}
#[test]
fn runner_labels_are_checked_again_before_yaml_is_made() {
    for label in [b"".as_slice(), b"x\nruns-on: hostile", b"x: y", &[b'a'; 65]] {
        assert!(temper_forge_setup::starter_workflow(label).is_none());
    }
    for label in [b"docker".as_slice(), b"._-", &[b'a'; 64]] {
        assert!(temper_forge_setup::starter_workflow(label).is_some());
    }
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), Some(first(b"bad\nlabel")));
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let player = settle(&mut service, false);
    erased(&mut service, false);
    assert!(player.plans.is_empty(), "no Create is asked with a hostile label: {:?}", player.plans);
    assert!(service.engine.as_ref().unwrap().setup.script.as_ref().unwrap().is_empty());
}

#[test]
fn admin_create_makes_a_missing_organization_owned_by_the_verified_admin() {
    let mut service = service();
    ask(&mut service, bundle(1, ADMIN), Some(first(b"docker")));
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let run = create(&mut service, b"docker");
    end(&mut service, created(run));
    settle(&mut service, true);
    assert_eq!(admin_record(&service), Some(ADMIN));
    // The organization is the plan's work: with no owner given, Create makes it for the verified admin.
    assert!(given(&service).org_owner.is_none());
    assert!(given(&service).orgs.is_empty());
}

fn pending(service: &mut crate::Service) -> Token {
    ask(service, bundle(1, ADMIN), None);
    for _ in 0_u32..128 {
        let engine = service.engine.as_mut().unwrap();
        scan(engine);
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
        if let Some((run, _)) = engine.setup.public.first() {
            return *run;
        }
    }
    panic!("admin run admitted");
}
#[test]
fn busy_admin_connect_erases_its_unused_paste() {
    let mut service = service();
    let _run = pending(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let value = bundle(1, ADMIN);
    let digest = skein_lib::sha256::digest(value.expose());
    let number = records::CARRIED.checked_add(1).unwrap();
    engine.store.secrets(Token::new(901), fixtures::application_request(number, value));
    assert!(
        (match engine.store.host.above.pop() {
            Some(StoreEvent::Carried { number: found, .. }) => found == number,
            _ => false,
        })
    );
    public::admin_connect(engine, 1, Token::new(92), None, jig_domain_core::Carried { number, digest });
    assert_eq!(engine.store.erases, 1);
    assert!(
        (match engine.store.secrets(Token::new(902), Secrets::Get { owner: SecretOwner::Application, number }) {
            Some(StoreEvent::Secret { value: None, .. }) => true,
            _ => false,
        })
    );
    assert!(engine.events.iter().any(|event| match event {
        root::Event::Forge(event)
            if match event.as_ref() {
                domain::Event::ConnectAnswered {
                    answer: domain::ConnectAnswer::Refused(domain::ForgeRefusal::Busy),
                    ..
                } => true,
                _ => false,
            } =>
            true,
        _ => false,
    }));
    assert!(admin_record(&service).is_none());
}
#[test]
fn a_failed_keep_ends_the_admin_caller_and_erases_before_the_engine_stops() {
    let mut service = service();
    let run = pending(&mut service);
    let engine = service.engine.as_mut().unwrap();
    let origin =
        forge_records::Origin { kind: skein_forge_connection::settings::Kind::Forgejo, api: "127.0.0.1:3000".into() }
            .encode();
    lifecycle::keep(engine, 1, Item::Origin, &origin, Purpose::Host(run));
    let Some(StoreEvent::Kept { owner }) = engine.store.host.above.pop() else { panic!("pending keep") };
    answer(engine, StoreEvent::Corrupt { owner });
    assert!(engine.end.is_some());
    assert!(engine.setup.no_callers());
    assert!(engine.setup.core.runs().is_empty());
    assert!(engine.setup.writes.is_empty());
    assert_eq!(engine.store.erases, 1);
    scan(engine);
    assert!(engine.events.iter().any(|event| match event {
        root::Event::Forge(event)
            if match event.as_ref() {
                domain::Event::ConnectEnded { connected: false, .. } => true,
                _ => false,
            } =>
            true,
        _ => false,
    }));
    assert!(
        (match engine
            .store
            .secrets(Token::new(902), Secrets::Get { owner: SecretOwner::Application, number: records::CARRIED })
        {
            Some(StoreEvent::Secret { value: None, .. }) => true,
            _ => false,
        })
    );
    crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
    assert!(admin_record(&service).is_none());
}
#[test]
fn an_ended_forge_finishes_the_admin_run_without_keeping_the_token() {
    let mut service = service();
    let run = pending(&mut service);
    let engine = service.engine.as_mut().unwrap();
    end_domain(engine);
    engine.setup.above.push(host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    advance(engine);
    assert!(engine.setup.no_callers());
    assert!(engine.setup.core.runs().is_empty());
    scan(engine);
    // Run the real root's end and erase decision.
    for _ in 0_u32..64 {
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
        scan(engine);
        if engine.store.erases > 0 && engine.domain.quiescent() {
            break;
        }
    }
    assert!(engine.domain.quiescent(), "end and erase decision settled");
    erased(&mut service, false);
}
#[test]
fn a_github_app_paste_cannot_decode_an_admin_bundle() {
    let mut service = routing_service(4, Duration::from_secs(60));
    let engine = service.engine.as_mut().unwrap();
    let value = bundle(1, ADMIN);
    let digest = skein_lib::sha256::digest(value.expose());
    engine.store.secrets(Token::new(901), fixtures::application_request(records::CARRIED, value));
    assert!(
        (match engine.store.host.above.pop() {
            Some(StoreEvent::Carried { number: found, .. }) => found == records::CARRIED,
            _ => false,
        })
    );
    public::connect(
        engine,
        1,
        Token::new(90),
        core::num::NonZeroU64::new(7).unwrap(),
        jig_domain_core::Carried { number: records::CARRIED, digest },
    );
    assert!(engine.setup.no_callers());
    assert!(engine.setup.core.runs().is_empty());
    scan(engine);
    assert!(engine.events.iter().any(|event| match event {
        root::Event::Forge(event)
            if match event.as_ref() {
                domain::Event::ConnectEnded { connected: false, why: Some(why), .. }
                    if why.as_ref() == b"the pasted value is not a key" =>
                    true,
                _ => false,
            } =>
            true,
        _ => false,
    }));
}

#[test]
fn reconcile_and_create_use_the_paste_instead_of_an_older_admin_record() {
    let mut service = service();
    row_placeholder(service.engine.as_mut().unwrap());
    ask(&mut service, bundle(1, ADMIN), Some(first(b"docker")));
    // Both plans read the paste, not the older record the forge's rows keep.
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let run = create(&mut service, b"docker");
    end(&mut service, created(run));
    settle(&mut service, true);
    assert_eq!(admin_record(&service), Some(ADMIN));
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forges().rows[0].first.as_ref().unwrap().state,
        domain::FirstState::Made { id: 1 }
    );
    erased(&mut service, true);
}

#[test]
fn a_managed_forge_on_this_host_is_served_the_listener() {
    let mut config = config();
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    let service = local_service(config, store());
    let engine = service.engine.as_ref().unwrap();
    let (settings, _) = engine.setup.pending.as_ref().unwrap();
    let host::Kind::Forgejo(given) = &settings.forges.get(0).unwrap().kind else { panic!("Forgejo") };
    assert_eq!(given.listener, Some(([127, 0, 0, 1], 7101).into()));
    assert!(given.orgs.is_empty());
    assert!(given.org_owner.is_none());
    assert!(!engine.setup.waiting_for_webhooks);
    assert!(engine.setup.lifecycle.local(1).unwrap().webhooks);
}

#[test]
fn admin_scope_refusals_reach_the_row_at_the_failed_stage() {
    for (step, subject, stage) in [
        (Stage::Admin, ADMIN_NAME, domain::SetupStage::Admin),
        (Stage::Bot, b"temper".as_slice(), domain::SetupStage::Bot),
    ] {
        let mut service = service();
        ask(&mut service, bundle(1, ADMIN), None);
        let run = reconcile(&mut service);
        end(&mut service, stop(run, step, subject, Why::Refused(403)));
        settle(&mut service, false);
        erased(&mut service, false);
        assert_eq!(
            service.engine.as_ref().unwrap().domain.forges().rows[0].ended_stop,
            Some(domain::AdminStop::Refused { status: 403, stage })
        );
    }
}

#[test]
fn admin_connect_refuses_a_first_organization_named_as_the_bot() {
    let mut service = service();
    let mut first = first(b"docker");
    first.org = b"TeMpEr".as_slice().into();
    ask(&mut service, bundle(1, ADMIN), Some(first));
    // An admitted connect would be Connecting; admission's CarriedUnused goes to jig, not the store.
    assert_eq!(service.engine.as_ref().unwrap().domain.forge_connection(1), domain::Connection::NotConnected);
    let mut player = Player::new();
    for _ in 0_u32..64 {
        player.turn(&mut service);
        let engine = service.engine.as_ref().unwrap();
        assert!(engine.setup.staged.is_empty() && engine.setup.no_callers() && engine.setup.core.runs().is_empty());
    }
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.domain.forge_connection(1), domain::Connection::NotConnected);
    assert!(engine.domain.forges().rows[0].first.is_none());
    assert!(player.plans.is_empty(), "no plan is asked for the bot's name: {:?}", player.plans);
    assert!(admin_record(&service).is_none());
}

#[test]
fn setup_refuses_a_carried_value_of_another_kind() {
    for kind in [jig_protocol_store::CarriedKind::Key, jig_protocol_store::CarriedKind::Moved] {
        let mut service = routing_service(4, Duration::from_secs(60));
        let engine = service.engine.as_mut().unwrap();
        let value = bundle(11, ADMIN);
        let digest = skein_lib::sha256::digest(value.expose());
        engine.store.secrets(Token::new(901), Secrets::Carry { kind, value });
        let Some(StoreEvent::Carried { number, .. }) = engine.store.host.above.pop() else { panic!("carried seed") };
        public::connect(
            engine,
            1,
            Token::new(90),
            core::num::NonZeroU64::new(7).unwrap(),
            jig_domain_core::Carried { number, digest },
        );
        assert!(engine.setup.no_callers());
        assert!(engine.setup.core.runs().is_empty());
        assert!(engine.events.iter().any(|event| match event {
            root::Event::Forge(event) => match event.as_ref() {
                domain::Event::ConnectEnded { connected: false, why: Some(why), .. } =>
                    why.as_ref() == b"the pasted value changed",
                _ => false,
            },
            _ => false,
        }));
    }
}

const LISTENER: core::net::SocketAddr =
    core::net::SocketAddr::V4(core::net::SocketAddrV4::new(core::net::Ipv4Addr::LOCALHOST, 7101));
/// The repositories of a managed forge reopened from its records, as the earlier life adopted them.
const OUTSIDE: &[&[u8]] = &[b"closed", b"open"];
/// The secret an Adopt draws and writes for a forge whose records hold none yet.
const DRAWN: &[u8] = b"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
/// What an owned forge's records already keep of its hook.
const HOOK: &[u8] = b"hook-secret";

fn sign_in(service: &mut crate::Service) {
    service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: skein_lib::ReplyTo::new(Token::new(100)),
        identity: jig_domain_people::Identity {
            key: jig_domain_people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
            login: b"owner".as_slice().into(),
            name: b"Owner".as_slice().into(),
        },
    }));
}
/// A connected Forgejo on this host with its listener, its owner signed in, and its plans played by the test: a
/// managed forge by default, an owned one with its admin token and hook secret kept.
pub(super) fn access_service(owned: bool) -> crate::Service {
    let mut config = if owned { local_config(true, false) } else { config() };
    config.webhooks = Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(LISTENER) });
    config.engine.jig.limits.core.authority.segments = 8;
    config.engine.jig.limits.core.people.amendment_bytes = 256;
    let mut store = store();
    if owned {
        kept_record(&mut store, 1, Item::AdminToken, ADMIN);
        kept_record(&mut store, 1, Item::WebhookSecret, HOOK);
    }
    let mut service = local_service(config, store);
    Plays::script(&mut service);
    service.engine.as_mut().unwrap().setup.waiting_for_webhooks = false;
    restore_local(&mut service);
    if !owned {
        ask(&mut service, bundle(1, ADMIN), None);
    }
    let mut player = Player::new();
    player.settle(&mut service);
    assert!(connected(service.engine.as_ref().unwrap()));
    sign_in(&mut service);
    for _ in 0_u32..32 {
        player.turn(&mut service);
    }
    service
}

pub(super) fn adopt_private(service: &mut crate::Service, key: u8) {
    adopt_request(service, b"closed", key);
    pump(service);
}
fn adopt_request(service: &mut crate::Service, name: &[u8], key: u8) {
    service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::Application {
        scope: jig_domain_people::ApplicationScope::Project(1),
        reply_to: skein_lib::ReplyTo::new(Token::new(u64::from(key))),
        sign_in: 1,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: root::Application::Forge(domain::Ask::Adopt(domain::Adoption {
            project: 1,
            home: false,
            forge: 1,
            host: b"forge.example".as_slice().into(),
            owner: b"other".as_slice().into(),
            name: name.into(),
            prefix: b"temper/".as_slice().into(),
            role: domain::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
}
/// The Adopt a person's adoption of `other/<name>` starts: the repository by its path.
pub(super) fn access_plan(service: &mut crate::Service, name: &[u8]) -> Token {
    let (run, plan) = Plays::next(service);
    let repository = host::Repository::Path { owner: b"other".as_slice().into(), name: name.into(), expected: None };
    assert_eq!(plan, host::Plan::Adopt { forge: 1, repository });
    run
}
/// The reads of an Adopt on a forge with a listener: the admin token the records keep, then the hook's secret. A
/// forge whose records hold none has the plan draw one and write it. Returns the secret the hook is made with.
pub(super) fn play_access(service: &mut crate::Service, run: Token, kept: Option<&[u8]>) -> Box<[u8]> {
    assert_eq!(Plays::read(service, run, I::AdminToken).unwrap().expose(), ADMIN);
    match (Plays::read(service, run, I::WebhookSecret), kept) {
        (Some(secret), Some(kept)) => {
            assert_eq!(secret.expose(), kept, "the records' secret");
            kept.into()
        }
        (None, None) => {
            Plays::write(service, run, I::WebhookSecret, DRAWN);
            DRAWN.into()
        }
        (Some(_), None) | (None, Some(_)) => panic!("the plan's read disagrees with the records"),
    }
}
/// The answer the setup layer gave the root for an adoption's access, once it has.
pub(super) fn access_answer(
    engine: &crate::engine::Engine,
    request: Option<Token>,
) -> Option<Result<(), domain::AdoptionRefusal>> {
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::AccessAnswered { request: found, answer, .. } = event.as_ref()
            && (request.is_none() || request == Some(*found))
        {
            return Some(*answer);
        }
    }
    None
}

#[test]
fn a_managed_adoption_on_this_host_grants_write_and_makes_one_hook_at_the_listener() {
    let mut service = access_service(false);
    // The hook is made at the listener the plan's Given holds (skein/tests/forge/setup's hooks and access stories);
    // the managed forge keeps no secret yet, so the plan draws one and temper keeps it.
    assert_eq!(given(&service).listener, Some(LISTENER));
    adopt_private(&mut service, 70);
    let run = access_plan(&mut service, b"closed");
    assert!(service.engine.as_ref().unwrap().setup.core.runs().contains_key(&run));
    let secret = play_access(&mut service, run, None);
    assert_eq!(
        service.engine.as_ref().unwrap().forge_records.rows.forge(1).unwrap().get(Item::WebhookSecret),
        Ok(&*secret)
    );
    assert!(access_answer(service.engine.as_ref().unwrap(), None).is_none(), "not before the plan's Done");
    Plays::end(&mut service, done(run));
    assert_eq!(access_answer(service.engine.as_ref().unwrap(), None), Some(Ok(())));
    assert!(service.engine.as_ref().unwrap().setup.core.runs().is_empty());
    // With its access answered, the adoption goes on to read the repository through the forge's connection.
    pump(&mut service);
    let Some(skein_io::Request::Connect { .. }) = service.engine.as_ref().unwrap().forge.io.iter().next() else {
        panic!("the adoption's first read dials the forge")
    };
}

// Neither opening configures a forge. The durable runtime row alone supplies its address, mode and bot.
fn managed_open(store: crate::store::Store) -> Box<crate::Service> {
    let mut config = config();
    config.forges = Box::new([]);
    config.setup = Box::new([]);
    config.identities = Box::new([]);
    config.webhooks = Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(LISTENER) });
    config.engine.jig.limits.core.authority.segments = 8;
    config.engine.jig.limits.core.people.amendment_bytes = 256;
    let mut service = Box::new(
        fixtures::configured_service_with_store(config, &fixtures::seeds(), None, List::with_capacity(0), Some(store))
            .unwrap(),
    );
    Plays::script(&mut service);
    // Answer the startup's kernel requests.
    for _ in 0_u32..4096 {
        for stage in crate::STAGES {
            crate::iterate_stage(&mut service, stage, Time::from_nanos(1), Wall::EPOCH);
        }
        fixtures::Kernel::new().answer(&mut service);
        let engine = service.engine.as_ref().unwrap();
        if engine.domain.ready() && engine.clients.starting.is_none() && !engine.setup.waiting_for_webhooks {
            assert!(service.take_handover_read().is_none(), "a runtime-managed forge needs no handover");
            return service;
        }
    }
    panic!("the managed runtime's service did not restore");
}

/// A repository adopted by an earlier life: the managed forge's access to it is the plans' to keep.
fn outside_repository(id: u32, name: &[u8]) -> domain::Repository {
    let mut row = local_repository();
    row.home = false;
    row.provider.repository = id;
    row.owner = b"other".as_slice().into();
    row.name = name.into();
    row
}
fn managed_first_life() -> Box<crate::Service> {
    let mut store = store();
    // An earlier adoption's hook secret, kept beside the access.
    kept_record(&mut store, 1, Item::WebhookSecret, HOOK);
    let config = config();
    let record = fixtures::configured_forge(&config.forges[0], &config.identities, &config.setup);
    assert_eq!(record.mode, domain::Mode::Managed);
    let mut writes = List::with_capacity(3);
    writes.push(root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::Forge(record)) })).unwrap();
    for (at, name) in OUTSIDE.iter().enumerate() {
        let row = outside_repository(repository_id(at), name);
        writes.push(root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::Repository(row)) })).unwrap();
    }
    fixtures::commit(&mut store, 1, writes.into_boxed());
    assert!(store.host.above.pop().is_some());
    let mut service = managed_open(store);
    assert_eq!(service.engine.as_ref().unwrap().domain.forge_connection(1), domain::Connection::NotConnected);
    ask(&mut service, bundle(1, ADMIN), Some(first(b"temper-host")));
    let run = reconcile(&mut service);
    end(&mut service, done(run));
    let run = create(&mut service, b"temper-host");
    // Beside the two repositories an earlier life adopted, the forge numbers the first repository third.
    end(&mut service, created_as(run, 3));
    settle(&mut service, true);
    erased(&mut service, true);
    sign_in(&mut service);
    let mut player = Player::new();
    for _ in 0_u32..32 {
        player.turn(&mut service);
    }
    assert!(player.plans.is_empty(), "no further plan: {:?}", player.plans);
    service
}

fn managed_row(service: &crate::Service) -> (domain::Connection, domain::First, Box<[domain::AdoptedRow]>) {
    let mut rows = service.engine.as_ref().unwrap().domain.forges().rows.into_vec();
    assert_eq!(rows.len(), 1);
    let row = rows.pop().unwrap();
    assert_eq!((row.number, row.mode, row.admin), (1, domain::Mode::Managed, true));
    assert!(match &row.connection {
        domain::Connection::Connected { .. } => true,
        _ => false,
    });
    let first = row.first.expect("first intent in the managed record");
    assert!(match first.state {
        domain::FirstState::Made { .. } => true,
        _ => false,
    });
    assert_eq!((first.org.as_ref(), first.repository.as_ref()), (b"work".as_slice(), b"hello".as_slice()));
    assert_eq!(row.repositories.len(), OUTSIDE.len());
    (row.connection, first, row.repositories)
}

fn change_provider(service: &mut crate::Service) -> (Box<[u8]>, Box<[jig_protocol_config::ProviderSetting]>) {
    use jig_domain_core::settings as s;
    let engine = service.engine.as_mut().unwrap();
    let (path, stock) = engine.take_providers_write().expect("restored stock provider copy");
    let mut changed = stock[0].clone();
    let endpoint = &mut changed.endpoints[0];
    endpoint.address = jig_protocol_config::EndpointAddress::Socket(([127, 0, 0, 1], 8082).into());
    endpoint.connect = Duration::from_secs(7);
    assert_ne!(changed, stock[0]);
    engine.step(root::Event::Party({
        let change = Box::new(s::Change {
            against: 1,
            running: s::Running::Stays,
            items: Box::new([s::Item {
                setting: s::Setting::Provider(1),
                edit: s::Edit::Set(s::Value::Provider(Box::new(changed.clone()))),
            }]),
        });
        root::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: skein_lib::ReplyTo::new(Token::new(102)),
                    sign_in: 1,
                    key: [72; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [72; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }));
    crate::tests::figures::settings_changed(engine, 2);
    let mut expected = stock;
    expected[0] = changed;
    assert_eq!(engine.take_providers_write(), Some((path.clone(), expected.clone())));
    (path, expected)
}

fn repository_id(at: usize) -> u32 {
    u32::try_from(at).unwrap().checked_add(1).unwrap()
}
fn reopen_managed(mut service: Box<crate::Service>) -> Box<crate::Service> {
    service.engine.as_mut().unwrap().forge.down(skein_forge_connection::Request::Close);
    let previous = service.engine.take().unwrap();
    let store = fixtures::reopened_store(previous.store, &previous.env.limits);
    let mut restarted = managed_open(store);
    // The records alone reconcile every adopted repository, from the access and the hook secret they keep; the
    // grants and hooks that plan repairs are skein's (skein/tests/forge/setup's access and hooks stories).
    let (run, plan) = Plays::next(&mut restarted);
    let host::Plan::Reconcile { forge: 1, adopted } = plan else { panic!("a reconcile: {plan:?}") };
    assert_eq!(adopted.len(), OUTSIDE.len(), "{adopted:?}");
    for at in 0..OUTSIDE.len() {
        assert!(adopted.contains(&u64::from(repository_id(at))), "{adopted:?}");
    }
    for (item, kept) in [
        (I::AdminToken, ADMIN),
        (I::ApiToken, b"test-api".as_slice()),
        (I::GitToken, b"test-git"),
        (I::User, &BOT.to_le_bytes()),
        (I::WebhookSecret, HOOK),
    ] {
        assert_eq!(Plays::read(&mut restarted, run, item).unwrap().expose(), kept, "{item:?}");
    }
    Plays::end(&mut restarted, done(run));
    // The record keeps the first repository's intent as asked until an adoption commits its Made: the reopened forge
    // asks for it again, and the forge numbers the repository it already has the same (skein/tests/forge/setup's
    // create story a_second_creation_only_deletes_and_creates_the_hook).
    let (run, plan) = Plays::next(&mut restarted);
    let host::Plan::Create { forge: 1, org, repository, files } = plan else { panic!("the first again: {plan:?}") };
    assert_eq!((org.as_ref(), repository.as_ref()), (b"work".as_slice(), b"hello".as_slice()));
    assert_eq!(files.len(), 1);
    Plays::end(&mut restarted, created_as(run, 3));
    connection_answered(&mut restarted);
    let mut player = Player::new();
    player.settle(&mut restarted);
    assert!(player.plans.is_empty(), "{:?}", player.plans);
    let engine = restarted.engine.as_ref().unwrap();
    let (_, access) = engine.forge.starts.iter().last().expect("the connection starts from the records");
    assert_eq!(access.user, BOT);
    assert_eq!(access.webhook_secret.as_ref().expect("the kept secret").expose(), HOOK);
    restarted
}

#[test]
fn a_managed_forge_reopened_from_its_record_keeps_its_first_repository_provider_and_access() {
    let mut service = managed_first_life();
    let before = managed_row(&service);
    let provider = change_provider(&mut service);
    let mut restarted = reopen_managed(service);
    assert_eq!(managed_row(&restarted), before);
    assert_eq!(admin_record(&restarted), Some(ADMIN));
    assert_eq!(restarted.engine.as_mut().unwrap().take_providers_write(), Some(provider));
}

#[test]
fn an_adoption_without_admin_repository_scope_refuses_and_names_its_step() {
    let mut service = access_service(false);
    let engine = service.engine.as_mut().unwrap();
    public::adopt_access(engine, 1, Token::new(70), b"other".as_slice().into(), b"closed".as_slice().into(), None);
    let run = access_plan(&mut service, b"closed");
    assert_eq!(Plays::read(&mut service, run, I::AdminToken).unwrap().expose(), ADMIN);
    // A token without the repository scope stops the plan at its repository (skein/tests/forge/setup's access story
    // an_admin_token_without_write_repository_stops_adopt_refused).
    Plays::end(&mut service, stop(run, Stage::Repository, b"other/closed", Why::Refused(403)));
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(access_answer(engine, Some(Token::new(70))), Some(Err(domain::AdoptionRefusal::NoAccess)));
    let mut named = false;
    for note in &engine.notes {
        if let crate::Note::ForgeSetupStopped { number: 1, why } = note {
            assert_eq!(
                *why,
                crate::SetupStopped::Stopped {
                    plan: crate::SetupPlan::Adopt,
                    step: crate::SetupStep { stage: Stage::Repository, why: Why::Refused(403) }
                }
            );
            named = true;
        }
    }
    assert!(named);
    assert!(engine.setup.core.runs().is_empty());
    assert!(engine.setup.no_callers());
}
#[test]
fn a_second_access_is_in_flight_and_can_retry_after_the_first_plan() {
    let mut service = access_service(false);
    let engine = service.engine.as_mut().unwrap();
    for request in [70, 71] {
        public::adopt_access(
            engine,
            1,
            Token::new(request),
            b"other".as_slice().into(),
            b"closed".as_slice().into(),
            None,
        );
    }
    assert!(access_answered(engine, Some(Token::new(71)), domain::AdoptionRefusal::InFlight));
    let run = access_plan(&mut service, b"closed");
    assert!(service.engine.as_ref().unwrap().setup.script.as_ref().unwrap().is_empty(), "one plan for two asks");
    let secret = play_access(&mut service, run, None);
    Plays::end(&mut service, done(run));
    assert_eq!(access_answer(service.engine.as_ref().unwrap(), Some(Token::new(70))), Some(Ok(())));
    assert!(service.engine.as_ref().unwrap().setup.core.runs().is_empty());
    pump(&mut service);
    // The first plan's end freed the forge: the same adoption asks again, and the plan finds the secret kept.
    adopt_private(&mut service, 72);
    let run = access_plan(&mut service, b"closed");
    play_access(&mut service, run, Some(&secret));
    Plays::end(&mut service, done(run));
    assert_eq!(access_answer(service.engine.as_ref().unwrap(), None), Some(Ok(())));
}

#[test]
fn a_managed_start_stop_names_repository_on_the_row_and_offers_connect() {
    let mut service = service();
    let engine = service.engine.as_mut().unwrap();
    let run = Token::new(70);
    engine
        .setup
        .core
        .runs_mut()
        .insert(
            run,
            Run {
                forge: 1,
                kind: Kind::LocalReconcile,
                internal: true,
                extra: RunExtra { making: None, words: None, first: None, previous: domain::Connection::NotConnected },
            },
        )
        .unwrap();
    lifecycle::stopped(
        engine,
        run,
        reconcile::Failure {
            forge: 1,
            step: Stage::Repository,
            why: Why::Refused(403),
            subject: b"other/closed".as_slice().into(),
        },
    );
    for _ in 0_u32..16 {
        crate::engine::iterate(engine, Time::ZERO, Wall::EPOCH);
    }
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(
        engine.domain.forge_connection(1),
        domain::Connection::SetUpFailed { why: b"reconciling: Repository: Refused(403)".as_slice().into() }
    );
    assert!(engine.domain.forges().rows[0].admin, "Connect remains offered");
    ask(&mut service, bundle(1, ADMIN), None);
    assert_eq!(
        service.engine.as_ref().unwrap().domain.forge_connection(1),
        domain::Connection::Connecting,
        "Connect is admitted"
    );
}

#[test]
fn each_access_stop_answers_by_its_step_and_names_adopt() {
    use domain::AdoptionRefusal as Refusal;
    use reconcile::{Stage, Why};
    let cases = [
        (Stage::Admin, Why::Missing, Refusal::NoAccess),
        (Stage::Admin, Why::Down, Refusal::NoAccess),
        (Stage::Repository, Why::Missing, Refusal::NotFound),
        (Stage::Repository, Why::Refused(404), Refusal::NoAccess),
        (Stage::Repository, Why::Down, Refusal::Unreachable),
        (Stage::Repository, Why::TimedOut, Refusal::Unreachable),
        (Stage::State, Why::Busy, Refusal::InFlight),
        (Stage::Repository, Why::Unknown, Refusal::InvalidAnswer),
        (Stage::Bot, Why::Missing, Refusal::InvalidAnswer),
        (Stage::Bot, Why::Refused(403), Refusal::InvalidAnswer),
    ];
    let mut service = service();
    for (step, why, expected) in cases {
        let engine = service.engine.as_mut().unwrap();
        while engine.notes.pop().is_some() {}
        public::adopt_access(engine, 1, Token::new(70), b"other".as_slice().into(), b"closed".as_slice().into(), None);
        let run = *engine.setup.core.runs().first().unwrap().0;
        lifecycle::stopped(
            engine,
            run,
            reconcile::Failure { forge: 1, step, why, subject: b"other/closed".as_slice().into() },
        );
        assert!(engine.setup.core.runs().is_empty());
        assert!(engine.setup.no_callers());
        let mut answered = 0_u32;
        while let Some(event) = engine.events.pop() {
            if let root::Event::Forge(event) = event
                && let domain::Event::AccessAnswered { answer, .. } = *event
            {
                assert_eq!(answer, Err(expected), "{step:?} {why:?}");
                answered += 1;
            }
        }
        assert_eq!(answered, 1);
        assert!(engine.notes.iter().any(|note| match note {
            crate::Note::ForgeSetupStopped {
                number: 1,
                why: crate::SetupStopped::Stopped { plan: crate::SetupPlan::Adopt, step: found },
            } => found.stage == step && found.why == why,
            _ => false,
        }));
    }
}

#[test]
fn access_local_ends_and_full_entrances_answer_without_leaving_a_caller() {
    let mut service = service();
    for (reason, expected) in [
        (b"setup host: busy".as_slice(), domain::AdoptionRefusal::InFlight),
        (b"forge ended", domain::AdoptionRefusal::Unreachable),
    ] {
        let engine = service.engine.as_mut().unwrap();
        public::adopt_access(engine, 1, Token::new(70), b"other".as_slice().into(), b"closed".as_slice().into(), None);
        let run = *engine.setup.core.runs().first().unwrap().0;
        lifecycle::refused(engine, run, 1, reason.into());
        assert!(engine.setup.core.runs().is_empty() && engine.setup.no_callers());
        assert!(access_answered(engine, None, expected));
        while engine.events.pop().is_some() {}
    }
    for public_full in [false, true] {
        let engine = service.engine.as_mut().unwrap();
        if public_full {
            for number in 0..engine.setup.public.capacity() {
                engine
                    .setup
                    .public
                    .insert(
                        Token::new(u64::from(number)),
                        public::Caller::Reachable { forge: 1, request: Token::new(0), welcome: None },
                    )
                    .unwrap();
            }
        } else {
            engine.setup.env.limits.runs = 0;
        }
        public::adopt_access(engine, 1, Token::new(70), b"other".as_slice().into(), b"closed".as_slice().into(), None);
        assert!(access_answered(engine, None, domain::AdoptionRefusal::InFlight));
        while engine.events.pop().is_some() {}
        engine.setup.env.limits.runs = 4;
        engine.setup.public = Map::with_capacity(engine.setup.public.capacity());
    }
}

fn access_answered(engine: &crate::engine::Engine, request: Option<Token>, expected: domain::AdoptionRefusal) -> bool {
    engine.events.iter().any(|event| match event {
        root::Event::Forge(event) => match event.as_ref() {
            domain::Event::AccessAnswered { request: found, answer, .. } => {
                (request.is_none() || request == Some(*found)) && *answer == Err(expected)
            }
            _ => false,
        },
        _ => false,
    })
}

#[test]
fn a_secret_drawn_at_a_first_adoption_reaches_the_connection() {
    let mut service = access_service(false);
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(
        engine.forge_records.rows.forge(1).unwrap().get(Item::WebhookSecret),
        Err(forge_records::NotConnected::Incomplete)
    );
    assert!(engine.forge.starts.iter().last().unwrap().1.webhook_secret.is_none());
    adopt_private(&mut service, 70);
    let run = access_plan(&mut service, b"closed");
    let secret = play_access(&mut service, run, None);
    Plays::end(&mut service, done(run));
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.forge_records.rows.forge(1).unwrap().get(Item::WebhookSecret), Ok(&*secret));
    assert_eq!(
        engine
            .forge
            .starts
            .iter()
            .last()
            .unwrap()
            .1
            .webhook_secret
            .as_ref()
            .expect("connection receives the drawn secret")
            .expose(),
        &*secret
    );
    assert!(connected(engine));
}

// What follows is the one story whose subject is the connection, not a plan: a managed forge whose hook delivers
// nothing keeps reading the adopted repository over its wire. The connection reads from a Forgejo, so this test keeps
// the fake one, serving the plans and the connection as it always did.
// Repositories outside every bot team; API and git share their fixture ids.
fn access_peer(repos: &[(&[u8], bool)]) -> Forge {
    use skein_fake_forge_domain as git;
    use skein_fake_forge_forgejo as fake;
    let mut forge = Forge::new(false);
    let limits = skein_forge_kit::fixtures::fake_limits();
    let mut repositories = List::with_capacity(u32::try_from(repos.len()).unwrap());
    for (at, (name, _)) in repos.iter().enumerate() {
        repositories.push(fake::Repository { id: repository_id(at), full: (*name).into(), protected: None }).unwrap();
    }
    forge.service = fake::Service::new(
        fake::Config {
            hooks: None,
            base: b"http://127.0.0.1:9".as_slice().into(),
            tokens: List::with_capacity(0),
            users: List::with_capacity(0),
            repositories,
            max_response_items: 32,
            default_paging_num: 30,
            sources: Box::new([]),
            faults: fake::Faults { reset: 0, drop: 0, server_error: 0 },
        },
        &limits,
        7,
    )
    .unwrap();
    let setup = forge.service.setup_mut();
    let admin = setup.account(b"elsewhere-owner", true, b"");
    setup.token(
        admin,
        b"admin",
        &[b"write:admin", b"read:user", b"write:organization", b"write:repository"],
        Secret::new(ADMIN.into()),
    );
    let bot = setup.account(b"temper", false, b"temper:bot");
    for (name, token) in [(b"temper-api".as_slice(), b"test-api".as_slice()), (b"temper-git", b"test-git")] {
        setup.token(bot, name, &[b"read:user", b"write:repository"], Secret::new(token.into()));
    }
    setup.org(b"other", b"elsewhere-owner");
    for (at, (name, private)) in repos.iter().enumerate() {
        let id = repository_id(at);
        if *private {
            forge.service.setup_mut().private(u64::from(id)).unwrap();
        }
        git::repository(
            &mut forge.git,
            &forge.config,
            git::api::Setup {
                id,
                name: (*name).into(),
                default: b"main".as_slice().into(),
                tree: Box::new([]),
                labels: Box::new([]),
                checks: git::api::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: Box::new([]),
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: 0,
                    reruns: 0,
                    cue: None,
                },
                workflows: Box::new([]),
                protection: None,
                hooked: false,
            },
        );
    }
    forge
}

/// A managed Forgejo on this host, connected through its real plans on the fake forge, its owner signed in.
fn access_host() -> (crate::Service, Forge) {
    let mut forge = access_peer(&[(b"other/closed", true)]);
    let mut config = config();
    config.webhooks = Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(LISTENER) });
    config.engine.jig.limits.core.authority.segments = 8;
    config.engine.jig.limits.core.people.amendment_bytes = 256;
    let store = store_for(forge.service.setup().find(b"temper").unwrap().id);
    let mut service = local_service(config, store);
    service.engine.as_mut().unwrap().setup.waiting_for_webhooks = false;
    restore_local(&mut service);
    ask(&mut service, bundle(1, ADMIN), None);
    for tick in 1..20_000 {
        turn(&mut service, &mut forge, tick);
        if connected(service.engine.as_ref().unwrap()) {
            break;
        }
    }
    assert!(connected(service.engine.as_ref().unwrap()));
    sign_in(&mut service);
    for tick in 20_000..20_032 {
        turn(&mut service, &mut forge, tick);
    }
    (service, forge)
}
fn turn(service: &mut crate::Service, forge: &mut Forge, tick: u64) {
    let engine = service.engine.as_mut().unwrap();
    scan(engine);
    while engine.notes.pop().is_some() {}
    while engine.setup.answers.pop().is_some() {}
    engine.env.now = Time::from_nanos(tick.checked_mul(TURN_NANOS).unwrap());
    advance(engine);
    engine.forge.iterate(engine.env.now, Wall::EPOCH);
    forge.turn_io(engine);
    forge.turn_server(engine);
    for _ in 0_u32..4 {
        scan(engine);
        crate::engine::iterate(engine, engine.env.now, Wall::EPOCH);
        if root_idle(engine) {
            scan(engine);
            forge.service.reclaim();
            return;
        }
    }
    panic!("admin turn did not drain the root's immediate work");
}
fn finish_access(service: &mut crate::Service, forge: &mut Forge) {
    finish_adoption(service, forge, b"closed", 20_032);
}

fn finish_adoption(service: &mut crate::Service, forge: &mut Forge, name: &[u8], from: u64) {
    for tick in from..from.checked_add(20_000).unwrap() {
        turn(service, forge, tick);
        let rows = service.engine.as_ref().unwrap().domain.forges();
        if rows.rows[0].repositories.iter().any(|row| row.name.as_ref() == name) {
            assert!(service.engine.as_ref().unwrap().setup.no_callers());
            for tick in tick.checked_add(1).unwrap()..tick.checked_add(17).unwrap() {
                turn(service, forge, tick);
            }
            let records = fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge);
            assert!(records.iter().any(|record| match record {
                root::Record::Forge { row } => match row.as_ref() {
                    domain::Stored::Repository(repository) =>
                        repository.name.as_ref() == name && !repository.home && repository.kinds.push,
                    _ => false,
                },
                root::Record::Core(_) => false,
            }));
            return;
        }
    }
    let records = fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge);
    panic!("adoption {name:?} did not finish: {records:?}; tally: {:?}", forge.service.tally());
}

#[test]
fn a_managed_forge_whose_hook_delivers_nothing_stays_connected_and_keeps_reading() {
    // Give the landing-tip and .temper/ exchanges millisecond turns before the clock
    // jumps past their deadlines to exercise the silent hook.
    const REVISION_TURNS: u64 = 128;
    let (mut service, mut forge) = access_host();
    adopt_request(&mut service, b"closed", 70);
    finish_access(&mut service, &mut forge);
    assert_eq!(forge.service.setup().repository_hooks(1).count(), 1);
    let now = service.engine.as_ref().unwrap().env.now.as_nanos();
    let from = now.checked_div(TURN_NANOS).unwrap().checked_add(1).unwrap();
    for tick in from..from.checked_add(REVISION_TURNS).unwrap() {
        turn(&mut service, &mut forge, tick);
    }
    for tick in 40_016_u64..40_272 {
        turn(&mut service, &mut forge, tick.checked_mul(10_000).unwrap());
    }
    let engine = service.engine.as_ref().unwrap();
    assert!(match engine.domain.forge_connection(1) {
        domain::Connection::Connected { .. } => true,
        _ => false,
    });
    let rows = engine.domain.forges();
    assert!(rows.rows[0].ended.is_none());
    assert!(rows.rows[0].ended_stop.is_none());
    forge.record_requests();
    for line in &forge.requests {
        assert!(!(contains(line, b"/hooks/") && contains(line, b"/tasks")));
    }
    let repository = skein_forge::api::Repository { forge: 1, repository: repository_id(0) };
    let records = fixtures::load(&mut service.engine.as_mut().unwrap().store, root::Range::Forge);
    let revision = records.iter().find_map(|record| {
        if let root::Record::Forge { row } = record
            && let domain::Stored::RepositoryRevision(revision) = row.as_ref()
            && revision.repository == repository
        {
            return Some(revision);
        }
        None
    });
    let revision = revision.expect("adoption read the repository's main branch without a webhook");
    assert_eq!(revision.number, 1, "{revision:?}");
    assert!(revision.commit.is_some() && revision.files.is_empty() && revision.refused.is_none(), "verified absence");
}

#[test]
fn a_managed_forge_elsewhere_is_served_no_listener() {
    let mut config = config();
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    let mut service = local_service(config, store());
    let roots = roots();
    service.configure_forge_runtime(
        crate::ForgeRuntime {
            log_family: None,
            log_origins: List::with_capacity(0),
            number: 0,
            address: ([192, 0, 2, 9], 443).into(),
            transport: skein_forge_connection::settings::Transport::Tls {
                server_name: skein_tls::Name::new("forge.example").unwrap(),
                trust: roots.clone(),
            },
        },
        roots,
    );
    let mut remote = fixtures::forge_record(2);
    remote.mode = domain::Mode::Managed;
    remote.place.api.host = b"192.0.2.9".as_slice().into();
    remote.place.api.port = 443;
    remote.place.api.tls = Some(b"forge.example".as_slice().into());
    crate::route::request(service.engine.as_mut().unwrap(), root::Request::ForgeKept(Box::new(remote)));
    let engine = service.engine.as_ref().unwrap();
    let host::Kind::Forgejo(given) = &engine.setup.served.get(&2).unwrap().kind else { panic!("Forgejo") };
    assert!(given.listener.is_none());
    assert!(!engine.setup.lifecycle.local(2).unwrap().webhooks);
    assert!(engine.forge.io.is_empty() && engine.setup.io.is_empty(), "no exchange with the documentation address");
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
