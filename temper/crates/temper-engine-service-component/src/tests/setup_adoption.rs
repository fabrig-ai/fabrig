use super::*;
use temper_engine_domain_forge as domain;
use temper_forge_setup::setup::{Account, Entry, Fake, Mode, Repository};

const HANDOVER: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
fn fake_configured() -> fixtures::ConfiguredEngine {
    let mut config = fixtures::configured_engine();
    config.forges[0].api = jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 9).into()));
    // A listener alone must not make Adopt draw a secret the connection cannot read.
    config.webhooks =
        Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(([127, 0, 0, 1], 7101).into()) });
    config.setup = Box::new([crate::settings::Setup {
        entry: Entry {
            forge: 1,
            directory: b"/data/forge".as_slice().into(),
            bot: Account { login: b"temper".as_slice().into(), email: b"temper@example.test".as_slice().into() },
            asked: false,
            mode: Mode::Fake(Fake {
                listen: ([127, 0, 0, 1], 9).into(),
                git: b"/data/git".as_slice().into(),
                owner: b"demo".as_slice().into(),
                repositories: Box::new([
                    Repository { name: b"widget".as_slice().into(), landing: b"main".as_slice().into() },
                    Repository { name: b"other".as_slice().into(), landing: b"main".as_slice().into() },
                ]),
            }),
        },
        handover: Some(Secret::new(HANDOVER.into())),
    }]);
    fixtures::fill_files(&mut config);
    config
}
fn configured(hooks: bool) -> fixtures::ConfiguredEngine {
    let mut config = fake_configured();
    config.without_records = Box::new([1]);
    config.forges[0].user = 0;
    config.identities[0].token = Secret::new(Box::new([]));
    config.setup[0].handover = None;
    if !hooks {
        config.webhooks = None;
    }
    config.limits.forge.repositories = 3;
    config.limits.forge.client.repositories = 3;
    config.limits.forge.output = 96;
    fixtures::fill_files(&mut config);
    config
}
fn record_answers(service: &mut crate::Service) {
    let engine = service.engine.as_mut().unwrap();
    // Startup's repository observations share the store queue with setup writes.
    crate::engine::answer(engine);
    while engine.setup.answers.pop().is_some() {}
    advance(engine);
}
pub(super) fn reconcile_bot(service: &mut crate::Service, face: &mut Face) {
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
}
#[expect(clippy::disallowed_macros, reason = "the protocol peer formats its repository fixture")]
pub(super) fn record_repository(service: &mut crate::Service, face: &mut Face, id: u64, permission: &[u8]) {
    local_sent(service, face, format!("GET /api/v1/repositories/{id} ").as_bytes());
    face.reply(service, format!(r#"{{"id":{id},"owner":{{"id":1,"login":"demo"}},"name":"widget","object_format_name":"sha1","default_branch":"main","default_merge_style":"merge","allow_merge_commits":true,"allow_squash_merge":true,"allow_rebase":true,"html_url":"http://127.0.0.1:9/demo/widget"}}"#).as_bytes());
    local_sent(service, face, b"/collaborators/temper/permission ");
    assert!(contains(&face.wire.received, b"test-admin"));
    face.reply(service, permission);
}
/// The hook secret a reconcile's plan draws and writes when the forge has a listener.
const HOOK_SECRET: &[u8] = b"drawn-hook-secret-of-the-reconcile";
// What the plans do on the forge (the bot's checks, the repositories' access, the hooks) is skein's:
// skein-forge-setup's reconcile and adopt tests and skein/tests/forge/setup. temper's part is the plans it starts,
// in order, what it answers their reads and writes with, and what it does at their ends.
fn records_reconciled(hooks: bool, handover: bool) -> (crate::Service, Box<[u8]>) {
    use skein_forge_setup::item::Item as I;
    let mut config = configured(hooks);
    if handover {
        config.setup[0].handover = Some(Secret::new(b"test-admin".as_slice().into()));
    }
    let mut service = local_service(config, local_store(true));
    Plays::script(&mut service);
    restore_local(&mut service);
    if handover {
        let (run, plan) = Plays::next(&mut service);
        let host::Plan::TakeOver { forge: 1, admin_token } = plan else { panic!("a takeover: {plan:?}") };
        assert_eq!(admin_token.expose(), b"test-admin", "the handover's token");
        assert!(service.take_handover_removal().is_none(), "no removal before Kept");
        Plays::write(&mut service, run, I::AdminToken, b"test-admin");
        assert!(service.take_handover_removal().is_none(), "Kept alone does not remove");
        Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
        let remove = service.take_handover_removal().expect("Done requests removal");
        assert!(service.take_handover_removal().is_none(), "one correlated removal");
        service.handover_removed(1, remove.run, Ok(()));
        advance(service.engine.as_mut().unwrap());
    }
    let (run, plan) = Plays::next(&mut service);
    let host::Plan::Reconcile { forge: 1, adopted } = plan else { panic!("a reconcile: {plan:?}") };
    assert_eq!(adopted.as_ref(), &[41], "the kept repository is reconciled");
    assert_eq!(Plays::read(&mut service, run, I::AdminToken).unwrap().expose(), b"test-admin");
    let secret: Box<[u8]> = if hooks {
        Plays::write(&mut service, run, I::WebhookSecret, HOOK_SECRET);
        HOOK_SECRET.into()
    } else {
        Box::new([])
    };
    assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
    Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    record_answers(&mut service);
    (service, secret)
}
#[test]
fn records_fake_takes_over_reconciles_adopts_in_order_then_connects_from_records() {
    use skein_forge_setup::item::Item as I;
    for hooks in [false, true] {
        let (mut service, secret) = records_reconciled(hooks, true);
        for id in [1, 2] {
            assert_eq!(service.engine.as_ref().unwrap().setup.lifecycle.adoptions.get(&1).unwrap().next.get(), id);
            let (run, plan) = Plays::next(&mut service);
            let host::Plan::Adopt { forge: 1, repository: host::Repository::Id(repository) } = plan else {
                panic!("an adoption: {plan:?}")
            };
            assert_eq!(repository.get(), id, "adoptions go in order");
            assert!(service.engine.as_ref().unwrap().forge.starts.is_empty());
            assert_eq!(Plays::read(&mut service, run, I::AdminToken).unwrap().expose(), b"test-admin");
            if hooks {
                // The hook uses the record's secret.
                assert_eq!(Plays::read(&mut service, run, I::WebhookSecret).unwrap().expose(), &*secret);
            }
            assert!(service.engine.as_ref().unwrap().forge.starts.is_empty(), "no Connect before the last Adopt Done");
            Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
        }
        let engine = service.engine.as_ref().unwrap();
        assert!(engine.setup.lifecycle.adoptions.is_empty());
        let (_, access) = engine.forge.starts.get(0).expect("Connect after every Adopt");
        assert_eq!(access.user, 42);
        assert_eq!(
            access.credential,
            skein_forge::credential::Credential::Token(Secret::new(b"test-api".as_slice().into()))
        );
        assert_eq!(access.webhook_secret, if hooks { Some(Secret::new(secret)) } else { None });
        assert_eq!(engine.forge_records.rows.forge(1).unwrap().get(Item::AdminToken).unwrap(), b"test-admin");
        assert!(service.take_handover_removal().is_none());
    }
}
#[test]
fn records_fake_stops_at_adopt_without_connecting_or_starting_the_next_repository() {
    let (mut service, _) = records_reconciled(false, false);
    let (run, plan) = Plays::next(&mut service);
    let host::Plan::Adopt { .. } = plan else { panic!("an adoption: {plan:?}") };
    // An admin token that is no admin's stops the adoption at its admin (skein-forge-setup's adopt tests).
    let failure = reconcile::Failure {
        forge: 1,
        step: reconcile::Stage::Admin,
        subject: b"person".as_slice().into(),
        why: reconcile::Why::NotAdmin,
    };
    Plays::end(&mut service, host::Event::Stop { run, failure });
    let engine = service.engine.as_ref().unwrap();
    assert!(engine.setup.lifecycle.adoptions.is_empty());
    assert!(engine.setup.core.runs().is_empty());
    assert!(engine.forge.starts.is_empty());
    assert!(engine.setup.script.as_ref().unwrap().is_empty(), "the next repository is not started");
    let mut stopped = false;
    for note in &engine.notes {
        if let crate::Note::ForgeSetupStopped { number: 1, why } = note {
            assert_eq!(
                why,
                &crate::SetupStopped::Stopped {
                    plan: crate::SetupPlan::Adopt,
                    step: crate::SetupStep { stage: reconcile::Stage::Admin, why: reconcile::Why::NotAdmin },
                }
            );
            stopped = true;
        }
    }
    assert!(stopped);
    let mut not_connected = false;
    for event in &engine.events {
        if let root::Event::Forge(value) = event
            && let domain::Event::Connection { forge: 1, state: domain::Connection::NotConnected } = value.as_ref()
        {
            not_connected = true;
        }
    }
    assert!(not_connected);
}
#[test]
fn records_fake_restart_reconciles_restored_repositories_and_adopts_only_the_missing_one() {
    for adopted in [1_u64, 2] {
        let mut store = local_store(true);
        let mut writes = List::with_capacity(2);
        for id in 1..=adopted {
            let mut repository = local_repository();
            repository.provider.repository = u32::try_from(id).unwrap();
            repository.name = if id == 1 { b"seeded-1".as_slice().into() } else { b"seeded-2".as_slice().into() };
            repository.project = u32::try_from(id + 1).unwrap();
            writes
                .push(root::Write::Save(root::Record::Forge { row: Box::new(domain::Stored::Repository(repository)) }))
                .unwrap();
        }
        fixtures::commit(&mut store, 2, writes.into_boxed());
        assert!(store.host.above.pop().is_some());
        let mut service = local_service(configured(false), store);
        Plays::script(&mut service);
        restore_local(&mut service);
        assert_eq!(service.engine.as_ref().unwrap().domain.adopted_ids(1).len(), usize::try_from(adopted + 1).unwrap());
        let (run, plan) = Plays::next(&mut service);
        let host::Plan::Reconcile { forge: 1, adopted: reconciled } = plan else { panic!("a reconcile: {plan:?}") };
        // Every restored repository is reconciled, beside the kept one.
        assert_eq!(reconciled.len(), usize::try_from(adopted + 1).unwrap(), "{reconciled:?}");
        for id in (1..=adopted).chain([41]) {
            assert!(reconciled.contains(&id), "{id} reconciled: {reconciled:?}");
        }
        Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
        record_answers(&mut service);
        if adopted == 1 {
            let (run, plan) = Plays::next(&mut service);
            let host::Plan::Adopt { forge: 1, repository: host::Repository::Id(repository) } = plan else {
                panic!("the missing adoption: {plan:?}")
            };
            assert_eq!(repository.get(), 2, "only the missing repository is adopted");
            Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
        }
        assert_eq!(service.engine.as_ref().unwrap().forge.starts.len(), 1);
        assert!(service.engine.as_ref().unwrap().setup.lifecycle.adoptions.is_empty());
        assert!(service.engine.as_ref().unwrap().setup.core.runs().is_empty());
    }
}
#[test]
fn records_fake_given_uses_the_webhooks_listener_without_a_file_secret() {
    for hooks in [false, true] {
        let config = configured(hooks);
        let endpoints = fixtures::configured_endpoints(&config, fixtures::forge_runtime()).unwrap();
        let (settings, _) = fixture_fixed(&config, &endpoints).unwrap();
        let host::Kind::Forgejo(given) = &settings.forges.get(0).unwrap().kind else { panic!("Forgejo Given") };
        assert_eq!(given.listener, if hooks { Some(([127, 0, 0, 1], 7101).into()) } else { None });
    }
}

#[test]
fn an_owned_adoption_makes_one_hook_at_the_listener() {
    // The hook is the plan's work, made at the listener its Given holds (skein/tests/forge/setup's hooks story
    // an_adopted_repository_gets_a_hook_to_the_listener); an owned forge's records already keep the secret it signs with.
    let mut service = admin_tests::access_service(true);
    let host::Kind::Forgejo(given) = &service.engine.as_ref().unwrap().setup.served.get(&1).unwrap().kind else {
        panic!("Forgejo")
    };
    assert_eq!(given.listener, Some(([127, 0, 0, 1], 7101).into()));
    admin_tests::adopt_private(&mut service, 70);
    let run = admin_tests::access_plan(&mut service, b"closed");
    admin_tests::play_access(&mut service, run, Some(b"hook-secret"));
    assert!(service.engine.as_ref().unwrap().setup.script.as_ref().unwrap().is_empty(), "one plan, no write");
    Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    assert_eq!(admin_tests::access_answer(service.engine.as_ref().unwrap(), None), Some(Ok(())));
}
