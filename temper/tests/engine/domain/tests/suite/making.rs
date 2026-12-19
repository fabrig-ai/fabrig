//! A made repository's connector act.
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use jig_domain_core as core;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, fixtures, store::Store, walking};

fn config(granted: bool) -> engine::Config {
    let mut config = walking::config(701);
    config.forges[0].mode = forge::Mode::Owned;
    if granted {
        config.core.grants = Box::new([people::ActGrant {
            connector: config.core.connectors[0],
            may: Box::new([people::ActKind::Adopt]),
        }]);
    }
    config
}
fn driver(granted: bool) -> Driver {
    let mut limits = fixtures::forge_limits();
    limits.people.act_grants = 1;
    let mut driver = Driver::with_repositories(
        Store::new(),
        std::array::from_fn(|_| config(granted)),
        &limits,
        &[(b"org", b"repo", 2)],
    );
    driver.settle();
    driver.store.seed(
        Box::new([
            engine::Record::Forge {
                row: Box::new(forge::Stored::Forge(forge::ForgeRecord {
                    person: None,
                    git_program: None,
                    link_client: None,
                    number: 1,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Owned,
                    state: forge::ForgeState::Kept,
                    place: forge::Place {
                        api: forge::Address { host: b"forge.example".as_slice().into(), port: 3000, tls: None },
                        git: b"http://forge.example:3000".as_slice().into(),
                        web: None,
                    },
                    read_only: false,
                    bot: forge::Bot {
                        login: b"temper".as_slice().into(),
                        name: b"Temper".as_slice().into(),
                        email: Box::new([]),
                    },
                    asked: true,
                    first: None,
                })),
            },
            engine::Record::Forge { row: Box::new(forge::Stored::ForgeNumber { last: 1 }) },
        ]),
        Box::new([]),
    );
    driver.reopen(config(granted));
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}
fn key() -> forge::MakingKey {
    forge::MakingKey { forge: 1, org: b"org".as_slice().into(), name: b"repo".as_slice().into() }
}
fn into(project: u32) -> forge::MakeInto {
    forge::MakeInto { project, home: true, host: b"forge.example".as_slice().into() }
}
fn event(driver: &mut Driver, event: forge::Event) {
    driver.send(engine::Event::Forge(Box::new(event)));
    driver.settle();
}
fn make(driver: &mut Driver, into: Option<forge::MakeInto>, scope: people::ApplicationScope) {
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope,
        reply_to: ReplyTo::new(Token::new(51)),
        sign_in: driver.session(),
        key: [51; 16],
        digest: [51; 32],
        carried: None,
        request: engine::Application::Forge(forge::Ask::MakeRepository {
            forge: 1,
            org: key().org,
            name: key().name,
            from: forge::MakeFrom::Empty,
            into,
        }),
    }));
    driver.settle();
}
fn kept(driver: &Driver) -> bool {
    driver.delivered.iter().any(|delivery| {
        matches!(
            delivery,
            engine::Delivery::Application {
                outcome: Some(engine::ApplicationAnswer::Make(forge::MakeAnswer::Kept)),
                ..
            }
        )
    })
}
fn row(driver: &Driver) -> &forge::RepositoryMaking {
    let engine::Record::Forge { row } = &driver.store.rows[&engine::Key::Forge(forge::Key::Making(key()))] else {
        panic!("making record")
    };
    let forge::Stored::Making(row) = row.as_ref() else { panic!("making row") };
    row
}

fn made(d: &mut Driver) {
    make(d, Some(into(1)), people::ApplicationScope::Own);
    assert!(kept(d), "making admitted");
    event(d, forge::Event::MakingStarted { key: key() });
    event(d, forge::Event::MakingMade { key: key(), id: 2, branch: b"main".as_slice().into() });
}
fn acted_adoptions(d: &Driver) -> usize {
    d.store
        .rows
        .values()
        .filter(|row| {
            matches!(
                row,
                engine::Record::Core(core::Record::People(people::Stored::Acted {
                    act,
                    outcome: people::Outcome::Adopted { project: 1 },
                    ..
                })) if act.scope == ApplicationScope::Project(1) && matches!(act.op, Op::Adopt { .. })
            )
        })
        .count()
}
fn adopted(d: &Driver) {
    assert_eq!(acted_adoptions(d), 1, "jig must retain the connector act's adoption answer");
    let engine::Record::Forge { row } = &d.store.rows
        [&engine::Key::Forge(forge::Key::Repository(skein_forge::api::Repository { forge: 1, repository: 2 }))]
    else {
        panic!("adopted repository")
    };
    let forge::Stored::Repository(row) = row.as_ref() else { panic!("repository row") };
    assert_eq!(row.project, 1);
    assert_eq!(row.role, forge::Role::Owned);
    assert!(row.home);
    assert_eq!(row.owner.as_ref(), b"org");
    assert_eq!(row.name.as_ref(), b"repo");
    assert!(
        d.store.rows.values().any(|record| matches!(record,
            engine::Record::Core(core::Record::People(people::Stored::Acted {
                act, ..
            })) if matches!(&act.op, Op::Adopt { adoption } if adoption.options[5].as_ref() == b"main")
        )),
        "the act lands on the branch the making returned"
    );
    assert_eq!(row.prefix.as_ref(), b"temper/");
    assert!(row.ci);
    assert!(row.checks.is_empty());
    assert!(!d.store.rows.contains_key(&engine::Key::Forge(forge::Key::Making(key()))), "adoption erases the making");
}
#[test]
fn a_restart_during_the_act_joins_it_and_adopts_once() {
    let mut d = driver(true);
    made(&mut d);
    d.send(engine::Event::Forge(Box::new(forge::Event::MakingAdopt { key: key() })));
    let mut cut = None;
    for _ in 0..200 {
        d.advance(false);
        cut = d.store.pending.iter().flat_map(|(_, writes)| writes).find_map(|write| {
            if let engine::Write::Save(engine::Record::Core(core::Record::People(people::Stored::Acted {
                key,
                act,
                ..
            }))) = write
                && matches!(act.op, Op::Adopt { .. })
            {
                Some(*key)
            } else {
                None
            }
        });
        if cut.is_some() {
            break;
        }
        if !d.store.pending.is_empty() {
            let number = d.store.apply();
            d.send(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }));
        }
    }
    let cut = cut.expect("cut before the act answer and making erasure commit together");
    assert!(matches!(row(&d).state, forge::MakingState::Adopting { .. }));
    d.reopen(config(true));
    d.forge = Some(temper_engine_domain_world::forge_stand::ForgeStand::with(&[(b"org", b"repo", 2)]));
    d.settle();
    d.send(engine::Event::Forge(Box::new(forge::Event::MakingAdopt { key: key() })));
    d.send(engine::Event::Forge(Box::new(forge::Event::MakingAdopt { key: key() })));
    d.settle();
    adopted(&d);
    assert!(
        d.store.rows.contains_key(&engine::Key::Core(core::Key::People(people::Key::Acted(cut)))),
        "the resumed act retains the same connector key"
    );
    let calls = d.forge.as_ref().expect("forge stand").calls;
    d.reopen(config(true));
    d.settle();
    let after_start = d.forge.as_ref().expect("forge stand").calls;
    assert_eq!(after_start, calls + 2, "startup reads only the home tip and its .temper listing");
    event(&mut d, forge::Event::MakingAdopt { key: key() });
    adopted(&d);
    assert_eq!(
        d.forge.as_ref().expect("forge stand").calls,
        after_start,
        "a kept act cannot adopt again after restart"
    );
}

#[test]
fn a_copy_mark_is_returned_to_the_service() {
    let mut d = driver(true);
    make(&mut d, None, people::ApplicationScope::Own);
    event(&mut d, forge::Event::MakingCopying { key: key() });
    assert!(row(&d).copying);
    assert!(
        d.immediate.iter().any(|request| matches!(request,
            engine::Request::MakingCopied { key: actual } if *actual == key()
        )),
        "the service must hear the connector's copy mark"
    );
}
