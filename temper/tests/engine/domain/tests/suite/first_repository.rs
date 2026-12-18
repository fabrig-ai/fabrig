//! Setup admission and repository identity at the real engine root.
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, fixtures, store::Store, walking};

fn driver(under_box: bool) -> Driver {
    driver_with_name_bytes(under_box, fixtures::forge_limits().forge.name_bytes)
}
fn driver_with_name_bytes(under_box: bool, name_bytes: u32) -> Driver {
    let mut limits = fixtures::forge_limits();
    limits.forge.name_bytes = name_bytes;
    let configs = std::array::from_fn(|_| {
        let mut config = walking::config(701);
        config.under_box = under_box;
        config.forges = Box::new([forge::Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number: 1,
            kind: forge::Kind::Forgejo,
            mode: forge::Mode::Owned,
            asked: true,
        }]);
        config
    });
    let mut driver = Driver::with_repositories(Store::new(), configs, &limits, &[(b"org", b"repo", 2)]);
    driver.hello(Token::new(7));
    driver.settle();
    driver.sign_in();
    driver.settle();
    event(&mut driver, forge::Event::Connection { forge: 1, state: forge::Connection::NotSetUp });
    driver
}
fn event(driver: &mut Driver, event: forge::Event) {
    driver.send(engine::Event::Forge(Box::new(event)));
    driver.settle();
}
fn setup(driver: &mut Driver, serial: u8, org: &[u8], repository: &[u8]) -> Option<engine::ApplicationAnswer> {
    setup_intent(
        driver,
        serial,
        forge::Making::Kept(1),
        forge::SetUpFirst::Empty { org: org.into(), repository: repository.into(), playground: false, sample: false },
    )
}
fn setup_intent(
    driver: &mut Driver,
    serial: u8,
    making: forge::Making,
    first: forge::SetUpFirst,
) -> Option<engine::ApplicationAnswer> {
    let reply = ReplyTo::new(Token::new(u64::from(serial)));
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: jig_domain_people::ApplicationScope::Deployment,
        reply_to: ReplyTo::new(Token::new(u64::from(serial))),
        sign_in: driver.session(),
        key: [serial; 16],
        digest: [serial; 32],
        carried: None,
        request: engine::Application::Forge(forge::Ask::SetUp { forge: making, first }),
    }));
    driver.settle();
    driver.delivered.iter().rev().find_map(|value| {
        if let engine::Delivery::Application { to, outcome } = value
            && *to == reply
        {
            return outcome.clone();
        }
        None
    })
}
fn forges(driver: &mut Driver) -> forge::Forges {
    driver.serial += 1;
    let watcher = Token::new(driver.serial + 900);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: jig_domain_core::documents::Watched::Application {
            scope: jig_domain_people::ApplicationScope::Deployment,
            connector: walking::config(701).core.connectors[0],
            subject: Token::new(0),
        },
        window: jig_domain_core::documents::Window { rows: 4, after: None },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let engine::Delivery::Forges { watcher: actual, forges, .. } = delivery
                && *actual == watcher
            {
                return Some(forges.clone());
            }
            None
        })
        .unwrap_or_else(|| panic!("owner forges missing: {:?}", driver.delivered))
}

#[test]
fn first_repository_row_is_volatile_across_restart() {
    // protocol/setup/owned-repositories.md, 1: even made(id) is volatile, never recovered as an adoption.
    let mut driver = driver(true);
    let _ = setup(&mut driver, 58, b"work", b"hello");
    event(&mut driver, forge::Event::FirstMade { forge: 1, id: 2 });
    let rows = forges(&mut driver);
    assert!(rows.rows[0].first.is_some());
    let store = driver.store.fork();
    let mut restarted = Driver::configured(
        store,
        std::array::from_fn(|_| {
            let mut config = walking::config(701);
            config.under_box = true;
            config.forges = Box::new([forge::Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: 1,
                kind: forge::Kind::Forgejo,
                mode: forge::Mode::Owned,
                asked: true,
            }]);
            config
        }),
        &fixtures::forge_limits(),
    );
    restarted.hello(Token::new(7));
    restarted.settle();
    restarted.sign_in();
    restarted.settle();
    assert!(forges(&mut restarted).rows[0].first.is_none(), "restart must forget the first repository's made row");
    assert!(
        !restarted.immediate.iter().any(|request| matches!(request, engine::Request::SetUp { .. })),
        "a restart must not replay volatile intent"
    );
}

#[test]
fn replay_of_an_answered_setup_does_not_start_the_box_twice() {
    // domain/forge/adoption-connection.md, 1; client/forge/records.md: SetUp is keyed like adoption.
    let mut driver = driver(true);
    let _ = setup(&mut driver, 62, b"work", b"hello");
    let request = driver
        .immediate
        .iter()
        .find_map(|request| if let engine::Request::SetUp { request, .. } = request { Some(*request) } else { None })
        .expect("first box request");
    event(&mut driver, forge::Event::SetUpAnswered { forge: 1, request, answer: forge::SetUpAnswer::SettingUp });
    event(&mut driver, forge::Event::Connection { forge: 1, state: forge::Connection::SettingUp { step: None } });
    driver.immediate.clear();
    assert_eq!(
        setup(&mut driver, 62, b"work", b"hello"),
        Some(engine::ApplicationAnswer::SetUp(forge::SetUpAnswer::SettingUp))
    );
    assert!(
        !driver.immediate.iter().any(|request| matches!(request, engine::Request::SetUp { .. })),
        "same key and request must replay the answer, never start again"
    );
}

fn owned_config() -> engine::Config {
    let mut config = walking::config(701);
    config.under_box = true;
    config.forges = Box::new([]);
    let place = forge::Place {
        api: forge::Address { host: b"forge.example".as_slice().into(), port: 3000, tls: None },
        git: b"http://forge.example:3000".as_slice().into(),
        web: None,
    };
    config.machine = Some(forge::Machine { github: place, github_git_program: None });
    config
}
#[test]
fn a_forge_whose_start_was_never_heard_stays_unfinished_across_a_restart() {
    // protocol/setup/owned-repositories.md, 1: admission keeps the forge and its intent, not a made repository.
    let limits = fixtures::forge_limits();
    let mut driver = Driver::configured(Store::new(), std::array::from_fn(|_| owned_config()), &limits);
    driver.hello(Token::new(7));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let first = forge::SetUpFirst::Empty {
        org: b"work".as_slice().into(),
        repository: b"hello".as_slice().into(),
        playground: false,
        sample: false,
    };
    assert_eq!(setup_intent(&mut driver, 71, forge::Making::New(forge::ForgeAsk::Owned), first.clone()), None);
    let request = driver
        .immediate
        .iter()
        .find_map(|effect| {
            if let engine::Request::SetUp { forge: 1, request, first: intent, .. } = effect {
                assert_eq!(*intent, first);
                Some(*request)
            } else {
                None
            }
        })
        .expect("admitted setup reaches the box");
    event(&mut driver, forge::Event::SetUpAnswered { forge: 1, request, answer: forge::SetUpAnswer::SettingUp });
    event(&mut driver, forge::Event::Connection { forge: 1, state: forge::Connection::SettingUp { step: None } });
    assert_eq!(forges(&mut driver).rows[0].connection, forge::Connection::SettingUp { step: None });
    let mut store = driver.take_store();
    store.crash(71);
    let mut restarted = Driver::cold(store, owned_config(), &limits);
    restarted.hello(Token::new(7));
    restarted.settle();
    assert!(restarted.root.ready(), "the engine restored its store");
    restarted.sign_in();
    restarted.settle();
    let rows = forges(&mut restarted);
    assert_eq!(rows.rows.len(), 1);
    let row = &rows.rows[0];
    assert_eq!(row.number, 1);
    assert_eq!(row.mode, forge::Mode::Owned);
    assert_eq!(row.connection, forge::Connection::NotConnected, "the cut lost the connection progress");
    let repository = row.first.as_ref().expect("the intent survives with the unfinished forge");
    assert_eq!(repository.org.as_ref(), b"work");
    assert_eq!(repository.repository.as_ref(), b"hello");
    assert_eq!(repository.state, forge::FirstState::Making);
    assert!(
        !restarted.immediate.iter().any(|request| matches!(request, engine::Request::SetUp { .. })),
        "cold restore does not replay the owner's setup"
    );
}

#[test]
fn deferred_owned_rows_keep_their_choice_across_engine_restart() {
    let address: Box<[u8]> = Box::from(b"https://source.example/owner/repo".as_slice());
    for (first, starts_with) in [
        (forge::SetUpFirst::Nothing, forge::StartsWith::Nothing),
        (
            forge::SetUpFirst::Copies { addresses: Box::new([address.clone()]) },
            forge::StartsWith::Copies { addresses: Box::new([address]) },
        ),
    ] {
        let limits = fixtures::forge_limits();
        let mut driver = Driver::configured(Store::new(), std::array::from_fn(|_| owned_config()), &limits);
        driver.hello(Token::new(7));
        driver.settle();
        driver.sign_in();
        driver.settle();
        let _answer = setup_intent(&mut driver, 71, forge::Making::New(forge::ForgeAsk::Owned), first);
        event(
            &mut driver,
            forge::Event::Connection {
                forge: 1,
                state: forge::Connection::Connected { id: 1, login: b"temper".as_slice().into() },
            },
        );
        let rows = forges(&mut driver);
        assert_eq!(rows.rows[0].starts_with, starts_with);
        assert_eq!(rows.rows[0].first, None);
        let store = driver.store.fork();
        let mut restarted = Driver::configured(store, std::array::from_fn(|_| owned_config()), &limits);
        restarted.hello(Token::new(7));
        restarted.settle();
        restarted.sign_in();
        restarted.settle();
        let rows = forges(&mut restarted);
        assert_eq!(rows.rows[0].starts_with, starts_with);
        assert_eq!(rows.rows[0].first, None);
    }
}
