use super::*;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use skein_forge_setup::item::Item as I;

/// The settings the host is built from carry the listener's bound address, never the requested port zero.
fn assert_given_listener(engine: &crate::engine::Engine, expected: SocketAddr) {
    let (settings, _) = engine.setup.pending.as_ref().expect("settings wait for the host");
    let host::Kind::Forgejo(given) = &settings.forges.get(0).unwrap().kind else { panic!("Forgejo Given") };
    assert_eq!(given.listener, Some(expected), "the host's Given holds the bound address");
}

// The hook's URL is the plan's work: skein-forge-setup's `hook_urls_are_written_for_loopback_v4_and_v6`
// (reconcile tests) writes it from the Given's listener, and skein/tests/forge/setup's hooks stories make the hook
// there. temper's part is the listener the Given holds once the bind is typed, and the reconcile it then starts.
#[test]
fn reconcile_hands_the_forge_the_bound_webhook_address_after_a_port_zero_bind() {
    for (fake, bind_first, bound) in [
        (false, false, SocketAddr::from((Ipv4Addr::LOCALHOST, 41733))),
        (true, true, SocketAddr::from((Ipv4Addr::LOCALHOST, 41733))),
        (false, true, SocketAddr::from((Ipv6Addr::LOCALHOST, 41733))),
        (true, false, SocketAddr::from((Ipv6Addr::LOCALHOST, 41733))),
    ] {
        let mut config = local_config(true, fake);
        let mut requested = bound;
        requested.set_port(0);
        config.webhooks = Some(skein_forge_connection::hooks::Webhooks { listener: skein_io::Addr::Ip(requested) });
        let mut store = local_store(true);
        kept_record(&mut store, 1, Item::WebhookSecret, b"test-hook");
        let mut service = local_service(config, store);
        Plays::script(&mut service);
        let engine = service.engine.as_mut().unwrap();
        // Answer the unrelated worker listener so the real engine pass has routing room.
        for _ in 0..engine.workers.host.io.len() {
            let Some(skein_io::Request::Listen { owner, addr }) = engine.workers.host.io.pop() else {
                panic!("worker listener");
            };
            assert!(engine.workers.up(
                Time::ZERO,
                skein_io::Event::Listening { owner, listener: Token::new(78), addr },
                &mut engine.events,
            ));
        }
        engine.forge.iterate(Time::ZERO, Wall::EPOCH);
        let Some(skein_io::Request::Listen { owner, addr }) = engine.forge.io.pop() else {
            panic!("webhook listen");
        };
        assert_eq!(addr, skein_io::Addr::Ip(requested));
        if bind_first {
            engine.forge.up(skein_io::Event::Listening {
                owner,
                listener: Token::new(79),
                addr: skein_io::Addr::Ip(bound),
            });
            crate::engine::forge_pass(engine);
            assert!(!engine.setup.waiting_for_webhooks, "bind before records reaches the staged settings");
            assert_given_listener(engine, bound);
            assert!(engine.setup.component.is_none(), "the bind still waits for records");
        }
        load_records(engine);
        assert!(engine.forge_records.done());
        advance(engine);
        if !bind_first {
            assert!(engine.setup.component.is_none(), "loaded records still wait for the webhook bind");
            engine.forge.up(skein_io::Event::Listening {
                owner,
                listener: Token::new(79),
                addr: skein_io::Addr::Ip(bound),
            });
            crate::engine::forge_pass(engine);
            assert_given_listener(engine, bound);
        }
        restore_local(&mut service);
        let (run, plan) = Plays::next(&mut service);
        let host::Plan::Reconcile { forge: 1, adopted } = plan else { panic!("a reconcile: {plan:?}") };
        assert_eq!(adopted.as_ref(), &[41], "the kept repository is reconciled");
        // The plan reads the kept access, then the hook's secret once it reaches the repository.
        for (item, kept) in [
            (I::AdminToken, b"test-admin".as_slice()),
            (I::ApiToken, b"test-api"),
            (I::GitToken, b"test-git"),
            (I::User, &42_u64.to_le_bytes()),
            (I::WebhookSecret, b"test-hook"),
        ] {
            assert_eq!(Plays::read(&mut service, run, item).unwrap().expose(), kept, "{item:?}");
        }
        Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Nothing });
    }
}
