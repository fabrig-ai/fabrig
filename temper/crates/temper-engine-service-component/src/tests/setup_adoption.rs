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
        assert!(!service.engine.as_ref().unwrap().setup.core.local_adopting(1));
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
