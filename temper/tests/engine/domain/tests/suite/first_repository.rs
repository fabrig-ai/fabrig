//! Setup admission and repository identity at the real engine root.
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, fixtures, store::Store, walking};

fn event(driver: &mut Driver, event: forge::Event) {
    driver.send(engine::Event::Forge(Box::new(event)));
    driver.settle();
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
    // Admission keeps the forge and its intent, not a made repository.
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
