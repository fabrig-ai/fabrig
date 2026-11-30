//! Issued names precede live account rows in jig's restart walk
//! (jig's protocol/store/keys.md, 1.4, and protocol/store/loads.md, 2; domain/root-restart.md, 1.1).
use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_people as people;
use skein_lib::{Queue, ReplyTo, Token};
use temper_engine_domain::{self as engine, Key, Record};
use temper_engine_domain_world::{direct::Driver, store::Store, walking};

const SEED: u64 = 91;
const CLAUDE: u32 = 2;
const CHATGPT: u32 = 3;
const LOGIN: &[u8] = b"login";
// One declared program account and one imported sign-in account.
const ACCOUNTS: u32 = 2;
// The walking world's normal page holds the reservation and counter together.
const PAGE: u32 = 2;
// A one-row page crosses that same boundary through an exclusive `after`.
const SINGLE_ROW: u32 = 1;
// Six stored rows, read two at a time.
const PAGES: u32 = 3;
// The direct world's existing settlement step budget, with an earlier exit
// on the restore refusal so a stopped root need not become quiescent.
const RESTORE_STEPS: u32 = 200;

fn config() -> engine::Config {
    let mut config = walking::config(SEED);
    for model in &mut config.core.settings.models {
        model.provider = CLAUDE;
    }
    for charter in &mut config.core.defaults.charters {
        charter.policy.model.provider = CLAUDE;
    }
    config.core.settings.llm_providers = accounts::Providers {
        providers: Box::new([
            accounts::Provider {
                list: None,
                number: CLAUDE,
                name: b"Fake Claude".as_slice().into(),
                signed_in_plan: true,
                manage_usage: None,
                offers: accounts::Offers {
                    sign_in: false,
                    key: false,
                    programs: Box::new([b"claude_code".as_slice().into()]),
                },
            },
            accounts::Provider {
                list: None,
                number: CHATGPT,
                name: b"Fake ChatGPT".as_slice().into(),
                signed_in_plan: true,
                manage_usage: None,
                offers: accounts::Offers { sign_in: true, key: false, programs: Box::new([]) },
            },
        ]),
    };

    config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
    config
}

fn limits() -> engine::Limits {
    let mut limits = walking::limits();
    limits.accounts.accounts = ACCOUNTS;
    limits.accounts.holder_accounts = ACCOUNTS;
    // The core reserves per-run slots for configured credentials and accounts.
    limits.fleet.grants = limits.accounts.credentials + ACCOUNTS;
    limits
}

fn kept_store() -> Store {
    // Start empty: Driver::configured seeds deployment key accounts, which
    // would consume both slots before either operation in this story.
    let mut driver = Driver::cold(Store::new(), config(), &limits());
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(101)),
                sign_in: driver.session(),
                key: [1; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::DeclareProgram { provider: CLAUDE, join: None, name: LOGIN.into() },
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    // Play only the imported record's component boundary, with no real login
    // or credential bytes. The root and accounts child write the durable rows.
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(102)),
                sign_in: driver.session(),
                key: [2; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::MoveIn { digest: [7; 32] },
            },
        )),
        carrying: Some(jig_domain_core::Carrying::Key(core::Carried { number: 1_u64 << 63, digest: [7; 32] })),
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let source = driver
        .protocol
        .accounts
        .iter()
        .find_map(|request| {
            if let accounts::Request::Signing(accounts::Signing::Open { source, .. }) = request {
                Some(*source)
            } else {
                None
            }
        })
        .expect("the fake component is asked to open the imported record");
    driver.send(engine::Event::Account(accounts::Event::Opened {
        source,
        provider: CHATGPT,
        subject: b"fake-chatgpt-owner".as_slice().into(),
        display: b"Fake owner".as_slice().into(),
    }));
    driver.settle();
    driver.protocol.sign_in_sources.insert(source);
    driver.send(engine::Event::Account(accounts::Event::Adopted { source, kept: true }));
    driver.settle();
    // Open an independent copy of the durable backing in a fresh component.
    driver.store.fork()
}

fn account_key(key: accounts::Key) -> Key {
    Key::Core(core::Key::Accounts(key))
}

#[test]
fn declared_and_imported_rows_walk_reservations_before_the_counter() {
    let mut store = kept_store();
    let range = engine::Range::Core(engine::CoreRange::Accounts);
    let mut after = None;
    let mut keys = Vec::new();
    for _ in 0..PAGES {
        let (rows, next) = store.page(&range, after.as_ref(), PAGE);
        temper_engine_domain_world::store::page_rules(&range, after.as_ref(), &rows, next.as_ref())
            .expect("real account writer walk");
        keys.extend(rows.iter().map(Record::key));
        after = next;
    }
    assert_eq!(
        keys,
        vec![
            account_key(accounts::Key::Issued { number: 1 }),
            account_key(accounts::Key::Next),
            account_key(accounts::Key::Account { number: 0 }),
            account_key(accounts::Key::Account { number: 3 }),
            account_key(accounts::Key::Source { account: 0, number: 1 }),
            account_key(accounts::Key::Source { account: 3, number: 2 }),
        ]
    );
}

#[test]
fn restart_accepts_issued_and_counter_in_one_page() {
    let mut driver = Driver::cold(kept_store(), config(), &limits());
    for _ in 0..RESTORE_STEPS {
        driver.advance(true);
        if driver.root.start_stop().is_some() || driver.root.ready() {
            break;
        }
    }
    assert_eq!(driver.root.start_stop(), None, "restart must accept the store's accounts walk");
    assert!(driver.root.ready(), "restored accounts permit the startup switch");
}

#[test]
fn accounts_load_accepts_counter_after_an_issued_page_cursor() {
    use engine::loads::{self, Loads, Request};
    let mut store = kept_store();
    let range = engine::Range::Core(engine::CoreRange::Accounts);
    let (_, after) = store.page(&range, None, SINGLE_ROW);
    let (rows, next) = store.page(&range, after.as_ref(), SINGLE_ROW);
    let mut loads = Loads::new(&limits().loads);
    // Each loads entry point emits at most one request or terminal.
    let mut out = Queue::with_capacity(1);
    let waiter = Token::new(u64::MAX);
    let owner = loads::begin(&mut loads, waiter, range, after, SINGLE_ROW, &mut out).expect("load admitted");
    let _ = out.pop().expect("store request");
    loads::loaded(&mut loads, owner, rows, next, &mut out);
    let terminal = out.pop();
    assert_eq!(
        terminal,
        Some(Request::Loaded {
            waiter,
            rows: Box::new([Record::Core(core::Record::Accounts(accounts::Stored::Next { number: 4 }))]),
            next: Some(account_key(accounts::Key::Next)),
            cut: None,
        }),
        "accounts continuation must accept the counter after Issued without skipping it"
    );
}

fn issued(number: u32) -> accounts::Stored {
    accounts::Stored::Issued { number, holder: accounts::Holder::Party(1), name: LOGIN.into(), signed_out: false }
}

fn account(number: u32) -> accounts::Stored {
    accounts::Stored::Account {
        list: None,
        number,
        provider: CLAUDE,
        holder: accounts::Holder::Party(1),
        place: 0,
        uses: None,
        subject: Box::new([]),
        display: Box::new([]),
    }
}

fn checked_accounts(after: Option<accounts::Key>, rows: Vec<accounts::Stored>) -> Option<engine::loads::Request> {
    use engine::loads::{self, Loads};
    let mut loads = Loads::new(&limits().loads);
    // One load request or terminal per entry point.
    let mut out = Queue::with_capacity(1);
    let owner = loads::begin(
        &mut loads,
        Token::new(104),
        engine::Range::Core(engine::CoreRange::Accounts),
        after.map(account_key),
        PAGE,
        &mut out,
    )
    .expect("load admitted");
    let _ = out.pop().expect("store request");
    let rows = rows.into_iter().map(|row| Record::Core(core::Record::Accounts(row))).collect();
    loads::loaded(&mut loads, owner, rows, None, &mut out);
    out.pop()
}

#[test]
fn the_first_account_follows_the_counter_cursor() {
    assert_eq!(
        checked_accounts(Some(accounts::Key::Next), vec![account(0)]),
        Some(engine::loads::Request::Loaded {
            waiter: Token::new(104),
            rows: Box::new([Record::Core(core::Record::Accounts(account(0)))]),
            next: None,
            cut: None,
        })
    );
}

#[test]
fn ordinary_accounts_pages_still_refuse_duplicates_and_backwards_rows() {
    use accounts::Key;
    for (after, rows) in [
        (None, vec![issued(1), issued(1)]),
        (Some(Key::Issued { number: 2 }), vec![issued(1)]),
        (Some(Key::Account { number: 3 }), vec![account(0)]),
        (Some(Key::Next), vec![issued(1)]),
        (None, vec![accounts::Stored::Next { number: 4 }, issued(1)]),
    ] {
        assert_eq!(
            checked_accounts(after, rows),
            Some(engine::loads::Request::Unloaded { waiter: Token::new(104), failure: engine::loads::Failure::Order })
        );
    }
}

#[test]
fn real_account_writer_pages_reject_duplicate_backward_and_before_cursor_copies_in_the_oracle() {
    use temper_engine_domain_world::store::page_rules;
    let mut store = kept_store();
    let range = engine::Range::Core(engine::CoreRange::Accounts);
    let (rows, next) = store.page(&range, None, PAGE);
    page_rules(&range, None, &rows, next.as_ref()).expect("valid bounded fixture");
    assert_eq!(rows.len(), 2, "issued reservation before the counter");
    for altered in [vec![rows[0].clone(), rows[0].clone()], vec![rows[1].clone(), rows[0].clone()]] {
        assert!(page_rules(&range, None, &altered, None).is_err());
    }
    assert!(page_rules(&range, Some(&rows[1].key()), &rows[..1], None).is_err());
    assert!(
        page_rules(&range, None, &rows, Some(&rows[0].key())).is_err(),
        "cursor must agree with the last account row"
    );
}

#[test]
fn restored_imported_account_answers_export_and_finishes_the_move() {
    let mut driver = Driver::cold(kept_store(), config(), &limits());
    driver.protocol.sign_in_sources.insert(2);
    driver.settle();
    assert!(driver.root.ready(), "store recovery reopens the engine");
    driver.sign_in();
    driver.settle();
    let sign_in = driver.session();
    driver.delivered.clear();
    change_account(&mut driver, sign_in, 105, people::AccountChange::MoveOut { account: 3 });
    assert!(
        driver.protocol.accounts.iter().any(|request| matches!(
            request,
            accounts::Request::Signing(accounts::Signing::Withdraw { source: 2, .. })
        ))
    );
    driver.send(engine::Event::Account(accounts::Event::Withdrawn { source: 2, readable: true }));
    driver.settle();
    let number = driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let engine::Delivery::WebReply {
                reply: people::Reply::Outcome(people::Outcome::AccountMovingOut { account: 3, source: 2, number }),
                ..
            } = delivery
            {
                Some(*number)
            } else {
                None
            }
        })
        .expect("the restored engine answers the export request");
    driver.delivered.clear();
    change_account(&mut driver, sign_in, 106, people::AccountChange::Written { number });
    assert!(driver.delivered.iter().any(|delivery| matches!(
        delivery,
        engine::Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::AccountChanged), .. }
    )));
    assert!(
        driver
            .protocol
            .accounts
            .iter()
            .any(|request| matches!(request, accounts::Request::Signing(accounts::Signing::Forget { source: 2 })))
    );
    assert!(!driver.store.rows.contains_key(&account_key(accounts::Key::Account { number: 3 })));
}

#[test]
fn a_connected_plan_stays_usable_after_a_restart_without_reconnecting() {
    let mut config = walking::config(SEED);
    config.core.settings.llm_providers = accounts::Providers { providers: Box::new([plan_provider()]) };
    config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
    let mut driver = Driver::cold(Store::new(), config, &walking::limits());
    driver.settle();
    driver.sign_in();
    driver.settle();
    let sign_in = driver.session();
    driver.send(connect_plan(sign_in));
    driver.settle();
    let source = plan_source(&driver.protocol);
    driver.protocol.sign_in_sources.insert(source);
    for event in plan_sign_in(source) {
        driver.send(event);
        driver.settle();
    }
    let before = read_plan(&mut driver, source);
    let mut reopened = driver.cold_fork();
    // The account component still holds the sign-in; only the engine is reopened.
    reopened.protocol.sign_in_sources.insert(source);
    reopened.settle();
    assert!(reopened.root.ready());
    reopened.sign_in();
    reopened.settle();
    assert_ne!(reopened.session(), sign_in, "a fresh client session");
    assert_eq!(read_plan(&mut reopened, source), before, "the same held account");
    assert!(
        !reopened
            .protocol
            .accounts
            .iter()
            .any(|request| matches!(request, accounts::Request::Signing(accounts::Signing::SignIn { .. }))),
        "no new provider sign-in"
    );
}

pub(super) fn plan_provider() -> accounts::Provider {
    accounts::Provider {
        list: None,
        number: 1,
        name: b"Fake ChatGPT".as_slice().into(),
        signed_in_plan: true,
        manage_usage: None,
        offers: accounts::Offers { sign_in: true, key: false, programs: Box::new([]) },
    }
}

pub(super) fn connect_plan(sign_in: u64) -> engine::Event {
    engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(Token::new(103)), sign_in, key: [103; 16] },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountSignIn { holder: people::AccountHolder::Own, provider: 1 },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    })
}

pub(super) fn plan_source(protocol: &temper_engine_domain_world::protocol::Protocol) -> u32 {
    protocol
        .accounts
        .iter()
        .find_map(|request| {
            if let accounts::Request::Signing(accounts::Signing::SignIn { source, provider: 1 }) = request {
                Some(*source)
            } else {
                None
            }
        })
        .expect("sign-in routed to the account component")
}

pub(super) fn plan_sign_in(source: u32) -> [engine::Event; 3] {
    [
        accounts::Event::Visited { source, address: b"https://issuer/visit".as_slice().into() },
        accounts::Event::SignedIn {
            source,
            subject: b"plan-holder".as_slice().into(),
            display: b"Plan holder".as_slice().into(),
            declined: false,
            said: accounts::Said::default(),
        },
        accounts::Event::Component(accounts::FromComponent::Granted {
            account: source,
            generation: 1,
            valid: skein_lib::Duration::from_secs(3600),
            form: jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer),
        }),
    ]
    .map(engine::Event::Account)
}

fn read_plan(driver: &mut Driver, source: u32) -> (u64, u32) {
    use core::documents::{AccountState, Document, Watched, Window};
    let person = driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let engine::Delivery::WebReply { reply: people::Reply::SignedIn { person, .. }, .. } = delivery {
                Some(*person)
            } else {
                None
            }
        })
        .expect("signed-in party");
    let watcher = Token::new(104);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: Watched::Accounts,
        window: Window { rows: 4, after: None },
    }));
    driver.settle();
    let document = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let engine::Delivery::Document { watcher: named, document } = delivery
                && *named == watcher
                && let Document::Accounts(document) = document.as_ref()
            {
                Some(document)
            } else {
                None
            }
        })
        .expect("accounts document");
    assert!(document.settled && document.usable && !document.cut);
    assert!(document.signing.is_empty());
    assert_eq!(document.accounts.len(), 1);
    let account = document.accounts.get(0).expect("the party's plan");
    assert_eq!(account.provider, Some(1));
    assert!(account.plan && !account.cut);
    assert_eq!(account.holder, accounts::Holder::Party(person));
    assert_eq!(account.sources.len(), 1);
    let sign_in_source = account.sources.get(0).expect("the plan's only source");
    assert_eq!(sign_in_source.number, source);
    assert_eq!(sign_in_source.kind, accounts::Kind::SignIn);
    assert_eq!(sign_in_source.state, AccountState::Granted);
    assert!(sign_in_source.usable);
    (person, account.number)
}

fn change_account(driver: &mut Driver, sign_in: u64, request: u8, change: people::AccountChange) {
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(request))),
                sign_in,
                key: [request; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange { holder: people::AccountHolder::Own, change },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
}
