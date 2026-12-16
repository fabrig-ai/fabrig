//! The accounts document copies only its holder's facts and its asker's sign-ins.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "unit-test fixtures are ordinary Rust under programming-model.md section 10.2"
)]

pub(in crate::tests) mod catalogue;
mod lists;

use crate::engine::Request;
use crate::{
    documents::{AccountLine, Accounts, LastEnd, SignInLine, SourceLine},
    tests::*,
};
use jig_domain_link::{Form, Scheme};

const ALICE: u64 = 1;
const BOB: u64 = 2;
const ALICE_SIGN_IN: u64 = 10;
const BOB_SIGN_IN: u64 = 11;
const PROVIDER: u32 = 3;
const OWN: u32 = 20;
const OTHER: u32 = 30;
const DEPLOYMENT: u32 = 40;
const FIRST_SOURCE: u32 = 21;
const LAST_SOURCE: u32 = 22;
// A new source is numbered first, its new account second.
const MADE_ACCOUNT: u32 = 1;
const UNKNOWN: u64 = 99;

pub(in crate::tests) fn fixture(records: Vec<accounts::Stored>) -> (Core, Env<Limits>) {
    fixture_lists(records, false)
}

pub(in crate::tests) fn fixture_with_connectors(
    records: Vec<accounts::Stored>,
    connectors: &[u16],
) -> (Core, Env<Limits>) {
    fixture_with_roles_and_lists(
        records,
        Box::new([people::Holding { person: ALICE, role: people::Role::Owner }]),
        false,
        connectors,
    )
}
fn fixture_lists(records: Vec<accounts::Stored>, configured: bool) -> (Core, Env<Limits>) {
    fixture_with_roles_and_lists(
        records,
        Box::new([people::Holding { person: ALICE, role: people::Role::Owner }]),
        configured,
        &[],
    )
}
fn fixture_with_roles(records: Vec<accounts::Stored>, deployment_roles: Box<[people::Holding]>) -> (Core, Env<Limits>) {
    fixture_with_roles_and_lists(records, deployment_roles, false, &[])
}
fn fixture_with_roles_and_lists(
    records: Vec<accounts::Stored>,
    deployment_roles: Box<[people::Holding]>,
    configured: bool,
    connectors: &[u16],
) -> (Core, Env<Limits>) {
    let mut limits = limits();
    // Three holders, plus a second own account for the cut test.
    limits.accounts.accounts = 4;
    limits.accounts.holder_accounts = 2;
    let mut config = config(73);
    config.settings.endpoints[0].providers = Box::new([1, PROVIDER]);
    config.owners = Box::new([people::InitialOwner {
        project: people::DEPLOYMENT,
        identity: people::IdentityKey { provider: 0, subject: ALICE.to_be_bytes().into() },
    }]);
    config.settings.llm_providers = accounts::Providers {
        providers: Box::new([accounts::Provider {
            list: if configured {
                Some(accounts::ProviderList { keep: Box::new([b"*".as_slice().into()]), drop: Box::new([]) })
            } else {
                None
            },
            name: b"Fake".as_slice().into(),
            signed_in_plan: true,
            manage_usage: Some(b"https://usage.example/".as_slice().into()),
            number: PROVIDER,
            offers: accounts::Offers { sign_in: true, key: true, programs: Box::new([]) },
        }]),
    };
    config.connectors = Box::from(connectors);
    let mut core = seeded_core(config, &limits).expect("fixture core configuration");
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let people_env = env.with(limits.people);
    for (person, sign_in) in [(ALICE, ALICE_SIGN_IN), (BOB, BOB_SIGN_IN)] {
        let identity = people::Identity {
            key: people::IdentityKey { provider: 0, subject: person.to_be_bytes().into() },
            login: b"party".as_slice().into(),
            name: b"Party".as_slice().into(),
        };
        for record in [
            people::Stored::Person { number: person, identity },
            people::Stored::SignIn {
                number: sign_in,
                person,
                expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()),
            },
        ] {
            people::step(&mut core.people, &people_env, people::Event::Restore { record }, &mut out);
        }
    }
    for project in [0, 1] {
        people::step(
            &mut core.people,
            &people_env,
            people::Event::Restore {
                record: people::Stored::Roles {
                    project,
                    holdings: if project == people::DEPLOYMENT {
                        deployment_roles.clone()
                    } else {
                        Box::new([people::Holding { person: ALICE, role: people::Role::Owner }])
                    },
                },
            },
            &mut out,
        );
    }
    finish_people(&mut core.people, &people_env);
    for record in records {
        drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Restore { record })));
    }
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    (core, env)
}
pub(in crate::tests) fn account(number: u32, holder: accounts::Holder) -> accounts::Stored {
    accounts::Stored::Account {
        list: None,
        place: 0,
        uses: None,
        number,
        provider: PROVIDER,
        holder,
        subject: number.to_be_bytes().into(),
        display: b"Name".as_slice().into(),
    }
}
pub(in crate::tests) fn source(account: u32, number: u32, place: u32, kind: accounts::Kind) -> accounts::Stored {
    accounts::Stored::Source { account, number, place, kind, name: Box::new([]), held: None }
}
fn own_records() -> Vec<accounts::Stored> {
    vec![
        account(OWN, accounts::Holder::Party(ALICE)),
        source(OWN, LAST_SOURCE, 7, accounts::Kind::Key),
        source(OWN, FIRST_SOURCE, 2, accounts::Kind::SignIn),
    ]
}
fn mixed() -> Vec<accounts::Stored> {
    let mut records = own_records();
    records.extend([
        account(OTHER, accounts::Holder::Party(BOB)),
        source(OTHER, 31, 0, accounts::Kind::SignIn),
        account(DEPLOYMENT, accounts::Holder::Deployment),
        source(DEPLOYMENT, 41, 0, accounts::Kind::SignIn),
    ]);
    records
}
fn document(core: &Core, env: &Env<Limits>, party: u64) -> Accounts {
    let Document::Accounts(document) =
        make(core, &env.limits, party, &Subject::Accounts { party }, &window(), env.wall).expect("own accounts")
    else {
        panic!("accounts document")
    };
    *document
}
fn ask(core: &mut Core, env: &Env<Limits>, by: u64, key: u8, holder: people::AccountHolder) -> u32 {
    let sign_in = if by == ALICE { ALICE_SIGN_IN } else { BOB_SIGN_IN };
    let out = step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
                jig_domain_contract::requests::ApplicationScope::Own,
                ops::Op::AccountSignIn { holder, provider: PROVIDER },
            )),
            carrying: None,
            models: Box::new([]),
        },
    );
    let source = core.accounts.pending().get(0).unwrap_or_else(|| panic!("one sign-in under way: {out:?}")).source;
    core.reclaim();
    source
}
fn finish(core: &mut Core, env: &Env<Limits>, source: u32) {
    drop(step(
        core,
        env,
        CoreEvent::Account(accounts::Event::SignedIn {
            source,
            subject: b"new".as_slice().into(),
            display: b"Name".as_slice().into(),
            declined: false,
            said: jig_domain_accounts::Said::default(),
        }),
    ));
}
fn line(place: u32, number: u32, kind: accounts::Kind) -> SourceLine {
    SourceLine {
        name: None,
        place,
        number,
        kind,
        state: AccountState::Asking,
        usable: false,
        expiring: false,
        attention: false,
        spent_until: None,
    }
}

#[test]
fn a_partys_accounts_document_lists_its_own_accounts_with_their_sources_in_order() {
    for (configured, record, expected) in list_rows() {
        let (core, env) = fixture_lists(listed_records(record), configured);
        assert_eq!(
            document(&core, &env, ALICE).accounts.as_slice(),
            &[AccountLine {
                list: expected,
                facts: List::with_capacity(0),
                provider_name: Some(Text { bytes: b"Fake".as_slice().into(), cut: false }),
                manage_usage: Some(b"https://usage.example/".as_slice().into()),
                place: 0,
                uses: None,
                plan: true,
                number: OWN,
                provider: Some(PROVIDER),
                display: Text { bytes: b"Name".as_slice().into(), cut: false },
                holder: accounts::Holder::Party(ALICE),
                sources: list([
                    line(2, FIRST_SOURCE, accounts::Kind::SignIn),
                    line(7, LAST_SOURCE, accounts::Kind::Key)
                ]),
                cut: false,
            }]
        );
    }
}
fn list<T>(items: impl IntoIterator<Item = T>) -> List<T> {
    List::from_boxed(items.into_iter().collect())
}

#[test]
fn a_sign_in_under_way_is_shown_to_the_party_that_asked_and_unsettles_it() {
    let (mut core, env) = fixture(vec![]);
    let source = ask(&mut core, &env, ALICE, 1, people::AccountHolder::Own);
    let underway = document(&core, &env, ALICE);
    assert_eq!(
        underway.signing.as_slice(),
        &[SignInLine { source, provider: PROVIDER, holder: accounts::Holder::Party(ALICE) }]
    );
    assert!(!underway.settled);
    let other = document(&core, &env, BOB);
    assert!(other.signing.is_empty());
    assert!(other.settled);
    finish(&mut core, &env, source);
    let finished = document(&core, &env, ALICE);
    assert!(finished.signing.is_empty());
    assert!(!finished.settled);
    assert!(document(&core, &env, BOB).settled);
    grant(&mut core, &env, source);
    assert!(document(&core, &env, ALICE).settled);
}

#[test]
fn a_made_sign_in_settles_with_its_sources_first_answer() {
    const WATCHER: Token = Token::new(78);
    let (mut core, env) = fixture(vec![]);
    let source = ask(&mut core, &env, ALICE, 1, people::AccountHolder::Own);
    finish(&mut core, &env, source);
    drop(watch_outputs(
        &mut core,
        &env.limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: WATCHER,
            sign_in: ALICE_SIGN_IN,
            subject: Watched::Accounts,
            window: window(),
        }),
    ));
    drop(watch_outputs(
        &mut core,
        &env.limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: WATCHER }),
    ));
    drop(finish_watch_outputs(&mut core, &env.limits));
    let subject = core.flights.named_watch(WATCHER).expect("accounts watch").subject;
    assert!(core.watches.subject_marks().is_empty());

    let awaiting = document(&core, &env, ALICE);
    assert!(awaiting.signing.is_empty());
    assert!(!awaiting.settled, "making the account does not answer its source's want");
    let asking = line(0, source, accounts::Kind::SignIn);
    assert_eq!(awaiting.accounts.get(0).expect("made account").sources.as_slice(), core::slice::from_ref(&asking));

    grant(&mut core, &env, source);
    assert!(core.watches.subject_marks().contains(&subject));
    let settled = document(&core, &env, ALICE);
    assert!(settled.settled);
    assert_eq!(
        settled.accounts.get(0).expect("made account").sources.as_slice(),
        &[SourceLine { state: AccountState::Granted, usable: true, ..asking }]
    );
}

#[test]
fn the_document_keeps_how_the_last_sign_in_ended() {
    let (mut core, env) = fixture(vec![]);
    let source = ask(&mut core, &env, ALICE, 1, people::AccountHolder::Own);
    finish(&mut core, &env, source);
    assert_eq!(
        document(&core, &env, ALICE).last_end,
        Some(LastEnd { source, end: accounts::End::Made { account: MADE_ACCOUNT, declined: false } })
    );
    let source = ask(&mut core, &env, ALICE, 2, people::AccountHolder::Own);
    finish(&mut core, &env, source);
    core.drain_facts(&env.limits);
    assert_eq!(
        document(&core, &env, ALICE).last_end,
        Some(LastEnd { source, end: accounts::End::Renewed { account: MADE_ACCOUNT, declined: false } })
    );
    assert_eq!(document(&core, &env, BOB).last_end, None);
    let source = ask(&mut core, &env, BOB, 3, people::AccountHolder::Own);
    finish(&mut core, &env, source);
    assert_eq!(
        document(&core, &env, BOB).last_end,
        Some(LastEnd {
            source,
            end: accounts::End::Refused { refusal: accounts::Refusal::Held { provider: PROVIDER } }
        })
    );
}

fn grant(core: &mut Core, env: &Env<Limits>, source: u32) {
    drop(step(
        core,
        env,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: source,
            generation: 1,
            valid: Duration::from_secs(60),
        })),
    ));
}
#[test]
fn usable_follows_a_source_the_party_or_the_deployment_holds() {
    let mut records = own_records();
    records.extend([account(DEPLOYMENT, accounts::Holder::Deployment), source(DEPLOYMENT, 41, 0, accounts::Kind::Key)]);
    let (mut core, env) = fixture(records);
    assert!(!document(&core, &env, ALICE).usable);
    grant(&mut core, &env, FIRST_SOURCE);
    assert!(document(&core, &env, ALICE).usable);
    assert!(!document(&core, &env, BOB).usable);
    grant(&mut core, &env, 41);
    assert!(document(&core, &env, BOB).usable);
}

fn program_records(holder: accounts::Holder) -> Vec<accounts::Stored> {
    vec![
        account(OWN, holder),
        accounts::Stored::Issued {
            number: FIRST_SOURCE,
            holder,
            name: b"program".as_slice().into(),
            signed_out: false,
        },
        accounts::Stored::Source {
            account: OWN,
            number: FIRST_SOURCE,
            place: 0,
            kind: accounts::Kind::Program,
            name: b"program".as_slice().into(),
            held: None,
        },
    ]
}

#[test]
fn a_program_without_a_host_login_is_not_usable() {
    let (core, env) = fixture(program_records(accounts::Holder::Party(ALICE)));
    let doc = document(&core, &env, ALICE);
    assert!(!doc.usable);
    assert!(!doc.accounts.get(0).unwrap().sources.get(0).unwrap().usable);
}

#[test]
fn a_deployment_program_without_a_host_login_is_not_usable() {
    let (core, env) = fixture(program_records(accounts::Holder::Deployment));
    assert!(!document(&core, &env, ALICE).usable);
    let Document::Deployment(doc) = make(&core, &env.limits, ALICE, &Subject::Deployment, &window(), env.wall).unwrap()
    else {
        panic!("deployment document")
    };
    let account = doc.accounts.get(0).unwrap();
    assert!(!account.usable);
    assert!(!account.sources.get(0).unwrap().usable);
}

#[test]
fn an_unusable_program_passes_to_a_later_source_but_a_direct_source_holds_it() {
    let mut records = program_records(accounts::Holder::Party(ALICE));
    records.push(source(OWN, LAST_SOURCE, 1, accounts::Kind::Key));
    let (mut core, env) = fixture(records);
    grant(&mut core, &env, LAST_SOURCE);
    let doc = document(&core, &env, ALICE);
    assert!(doc.usable);
    assert!(!doc.accounts.get(0).unwrap().sources.get(0).unwrap().usable);
    change_account(
        &mut core,
        &env,
        accounts::Holder::Party(ALICE),
        accounts::Change::MoveSource { account: OWN, source: LAST_SOURCE, place: 0 },
    );
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Limited { account: LAST_SOURCE, reset: None })));
    assert!(!document(&core, &env, ALICE).usable);
}

#[test]
fn another_partys_accounts_subject_is_not_allowed() {
    let (core, env) = fixture(vec![]);
    assert_eq!(
        make(&core, &env.limits, ALICE, &Subject::Accounts { party: BOB }, &window(), env.wall),
        Err(Missing::NotAllowed)
    );
    assert_eq!(
        make(&core, &env.limits, UNKNOWN, &Subject::Accounts { party: UNKNOWN }, &window(), env.wall),
        Err(Missing::Unknown)
    );
}

#[test]
fn a_later_state_keeps_its_source_wall_with_any_clock() {
    let (mut core, env) = fixture(own_records());
    drop(step(
        &mut core,
        &env,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Failed {
            account: FIRST_SOURCE,
            failure: accounts::Failure::Later { after: Some(Duration::from_nanos(5)) },
        })),
    ));
    assert_eq!(
        document(&core, &env, ALICE).accounts.get(0).unwrap().sources.get(0).unwrap().state,
        AccountState::Later { until: Some(Wall::from_nanos(5)) }
    );
    let Document::Accounts(clock) = make_with_clock(
        &core,
        &env.limits,
        ALICE,
        &Subject::Accounts { party: ALICE },
        &window(),
        DocumentClock { now: env.now, wall: Wall::from_nanos(100) },
    )
    .unwrap() else {
        panic!("accounts document")
    };
    assert_eq!(
        clock.accounts.get(0).unwrap().sources.get(0).unwrap().state,
        AccountState::Later { until: Some(Wall::from_nanos(5)) }
    );
}

#[test]
fn the_accounts_document_is_cut_at_the_line_bound() {
    let mut records = own_records();
    records.extend([account(OTHER, accounts::Holder::Party(ALICE)), source(OTHER, 31, 0, accounts::Kind::SignIn)]);
    let (core, mut env) = fixture(records);
    env.limits.documents.lines = 1;
    let doc = document(&core, &env, ALICE);
    assert_eq!(doc.accounts.len(), 1);
    assert!(doc.cut);
    assert_eq!(doc.accounts.get(0).unwrap().sources.len(), 1);
    assert!(doc.accounts.get(0).unwrap().cut);
}

#[test]
fn the_deployment_document_lists_only_the_deployments_accounts_with_their_sources() {
    for (configured, record, expected) in list_rows() {
        let (core, mut env) = fixture_lists(listed_records(record), configured);
        env.limits.documents.lines = 1;
        let Document::Deployment(doc) =
            make(&core, &env.limits, ALICE, &Subject::Deployment, &window(), env.wall).unwrap()
        else {
            panic!("deployment document")
        };
        assert_eq!(doc.accounts.len(), 1);
        let account = doc.accounts.get(0).unwrap();
        assert_eq!(account.list, expected);
        assert_eq!(account.number, DEPLOYMENT);
        assert_eq!(account.provider, Some(PROVIDER));
        assert_eq!(account.display, Text { bytes: b"Name".as_slice().into(), cut: false });
        assert_eq!(account.holder, accounts::Holder::Deployment);
        assert_eq!(account.sources.as_slice(), &[line(0, 41, accounts::Kind::SignIn)]);
        assert!(!doc.cut, "the two parties' accounts do not count against deployment's bound");
    }
}

fn change_account(core: &mut Core, env: &Env<Limits>, holder: accounts::Holder, change: accounts::Change) {
    let mut out = Queue::uncapped();
    accounts::step(
        &mut core.accounts,
        &env.with(env.limits.accounts),
        accounts::Event::Change { request: Token::new(70), holder, change },
        &mut out,
    );
    let mut answered = false;
    while let Some(request) = out.pop() {
        if let accounts::Request::Answer { answer: accounts::Answer::Done, .. } = request {
            answered = true;
        }
    }
    assert!(answered);
}
#[test]
fn the_accounts_document_shows_uses_and_order() {
    let mut records = own_records();
    records.extend([
        account(25, accounts::Holder::Party(ALICE)),
        source(25, 26, 0, accounts::Kind::Key),
        account(DEPLOYMENT, accounts::Holder::Deployment),
        source(DEPLOYMENT, 41, 0, accounts::Kind::Key),
    ]);
    let (mut core, env) = fixture(records);
    let uses = Box::new([Use::Party(BOB), Use::Project(0)]);
    change_account(
        &mut core,
        &env,
        accounts::Holder::Party(ALICE),
        accounts::Change::SetUses { account: 25, uses: Some(uses) },
    );
    change_account(
        &mut core,
        &env,
        accounts::Holder::Party(ALICE),
        accounts::Change::MoveAccount { account: 25, place: 0 },
    );
    let result = document(&core, &env, ALICE);
    let rows = result.accounts.as_slice();
    assert_eq!(
        rows.iter().map(|r| (r.number, r.place, r.plan)).collect::<Vec<_>>(),
        vec![(25, 0, false), (OWN, 1, true)]
    );
    assert_eq!(rows[0].uses.as_ref().expect("explicit uses").as_slice(), &[Use::Party(BOB), Use::Project(0)]);
    assert_eq!(rows[1].uses, None);
    change_account(
        &mut core,
        &env,
        accounts::Holder::Deployment,
        accounts::Change::SetUses { account: DEPLOYMENT, uses: Some(Box::new([Use::Party(ALICE)])) },
    );
    let Document::Deployment(deployment) =
        make(&core, &env.limits, ALICE, &Subject::Deployment, &window(), env.wall).expect("owner deployment")
    else {
        panic!("deployment")
    };
    let row = deployment.accounts.get(0).expect("deployment account");
    assert_eq!((row.number, row.place, row.plan), (DEPLOYMENT, 0, false));
    assert_eq!(row.uses.as_ref().expect("deployment uses").as_slice(), &[Use::Party(ALICE)]);
    let mut short = env;
    short.limits.documents.lines = 1;
    let cut = document(&core, &short, ALICE);
    assert!(cut.cut);
    assert_eq!(cut.accounts.get(0).expect("first account").number, 25);
}
#[test]
fn serves_work_follows_the_uses() {
    let (mut core, env) = fixture(vec![
        account(OWN, accounts::Holder::Party(ALICE)),
        source(OWN, FIRST_SOURCE, 0, accounts::Kind::Key),
        account(DEPLOYMENT, accounts::Holder::Deployment),
        source(DEPLOYMENT, 41, 0, accounts::Kind::Key),
    ]);
    for source in [FIRST_SOURCE, 41] {
        drop(step(
            &mut core,
            &env,
            CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
                form: Form::Credential(Scheme::Key),
                account: source,
                generation: 1,
                valid: Duration::from_secs(60),
            })),
        ));
    }
    change_account(
        &mut core,
        &env,
        accounts::Holder::Deployment,
        accounts::Change::SetUses { account: DEPLOYMENT, uses: Some(Box::new([])) },
    );
    for (uses, alice, bob) in [
        (None, true, false),
        (Some(vec![Use::Party(BOB)]), false, true),
        (Some(vec![Use::Project(0)]), false, false),
        (Some(vec![]), false, false),
    ] {
        change_account(
            &mut core,
            &env,
            accounts::Holder::Party(ALICE),
            accounts::Change::SetUses { account: OWN, uses: uses.map(Vec::into_boxed_slice) },
        );
        assert_eq!((document(&core, &env, ALICE).usable, document(&core, &env, BOB).usable), (alice, bob));
    }
    change_account(
        &mut core,
        &env,
        accounts::Holder::Deployment,
        accounts::Change::SetUses { account: DEPLOYMENT, uses: None },
    );
    assert!(document(&core, &env, ALICE).usable && document(&core, &env, BOB).usable);
    change_account(
        &mut core,
        &env,
        accounts::Holder::Deployment,
        accounts::Change::SetUses { account: DEPLOYMENT, uses: Some(Box::new([Use::Party(ALICE)])) },
    );
    assert!(document(&core, &env, ALICE).usable);
    assert!(!document(&core, &env, BOB).usable);
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Limited { account: 41, reset: None })));
    assert!(!document(&core, &env, ALICE).usable);
}

#[test]
fn needs_sign_in_retains_party_and_deployment_source_lines() {
    let (mut core, env) = fixture(mixed());
    for source in [FIRST_SOURCE, 41] {
        grant(&mut core, &env, source);
        drop(step(
            &mut core,
            &env,
            CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Failed {
                account: source,
                failure: accounts::Failure::SignInAgain,
            })),
        ));
    }
    let party = document(&core, &env, ALICE);
    let Document::Deployment(deployment) =
        make(&core, &env.limits, ALICE, &Subject::Deployment, &window(), env.wall).unwrap()
    else {
        panic!("deployment document")
    };
    for (source, line) in [
        (FIRST_SOURCE, party.accounts.get(0).unwrap().sources.get(0).unwrap()),
        (41, deployment.accounts.get(0).unwrap().sources.get(0).unwrap()),
    ] {
        assert_eq!(line.number, source);
        assert_eq!(line.kind, accounts::Kind::SignIn);
        assert_eq!(line.state, AccountState::SignInAgain);
        assert!(line.attention);
        assert!(!line.usable);
    }
    assert_eq!(party.accounts.len(), 1);
    assert_eq!(deployment.accounts.len(), 1);
}

#[test]
fn the_providers_uses_rule_checks_people_and_projects_for_plans_and_llm_keys() {
    const SERVICE: u64 = 3;
    for kind in [accounts::Kind::SignIn, accounts::Kind::Key] {
        let (mut core, env) =
            fixture(vec![account(OWN, accounts::Holder::Party(ALICE)), source(OWN, FIRST_SOURCE, 0, kind)]);
        let mut limits = env.limits.people;
        limits.people = 3;
        limits.projects = 3;
        limits.holdings = 3;
        core.people =
            people::Domain::new(&limits, Box::new([]), core.settings.configured().deployment_provider, Box::new([]));
        core.people.start_restore(Wall::EPOCH);
        let penv = env.with(limits);
        let mut out = Queue::uncapped();
        for (party, provider) in [(ALICE, 0), (BOB, 0), (SERVICE, core.settings.configured().deployment_provider)] {
            people::step(
                &mut core.people,
                &penv,
                people::Event::Restore {
                    record: people::Stored::Person {
                        number: party,
                        identity: people::Identity {
                            key: people::IdentityKey { provider, subject: party.to_be_bytes().into() },
                            login: Box::new([]),
                            name: Box::new([]),
                        },
                    },
                },
                &mut out,
            );
        }
        for (project, parties) in [(0, vec![ALICE, SERVICE]), (1, vec![ALICE, BOB]), (2, vec![])] {
            people::step(
                &mut core.people,
                &penv,
                people::Event::Restore {
                    record: people::Stored::Roles {
                        project,
                        holdings: parties
                            .into_iter()
                            .map(|person| people::Holding { person, role: people::Role::Member })
                            .collect(),
                    },
                },
                &mut out,
            );
        }
        finish_people(&mut core.people, &penv);
        assert!(core.people.ready());
        let plan = kind == accounts::Kind::SignIn;
        for (payer, expected) in [
            (people::Use::Party(ALICE), Ok(())),
            (people::Use::Party(SERVICE), Ok(())),
            (people::Use::Party(BOB), if plan { Err(people::Refusal::Provider) } else { Ok(()) }),
            (people::Use::Project(0), Ok(())),
            (people::Use::Project(1), if plan { Err(people::Refusal::Provider) } else { Ok(()) }),
            (people::Use::Project(2), Ok(())),
            (people::Use::Party(UNKNOWN), Err(people::Refusal::Unknown)),
            (people::Use::Project(99), Err(people::Refusal::Unknown)),
        ] {
            let result = crate::routing::party::account_requests::change(
                &core,
                accounts::Holder::Party(ALICE),
                people::AccountChange::SetUses { account: OWN, uses: Some(Box::new([payer])) },
            );
            assert_eq!(result.map(|_| ()), expected, "{kind:?}, {payer:?}");
        }
        let empty: Box<[people::Use]> = Box::new([]);
        for uses in [None, Some(empty)] {
            crate::routing::party::account_requests::change(
                &core,
                accounts::Holder::Party(ALICE),
                people::AccountChange::SetUses { account: OWN, uses },
            )
            .expect("the holder may keep default or empty uses");
        }
        assert_eq!(
            crate::routing::party::account_requests::change(
                &core,
                accounts::Holder::Party(BOB),
                people::AccountChange::SetUses { account: OWN, uses: None }
            )
            .err(),
            Some(people::Refusal::Unknown)
        );
    }
    assert_eq!(people::USES, accounts::USES);
}

fn list_rows() -> [(bool, Option<accounts::ListRecord>, Option<AccountList>); 4] {
    let full = accounts::ListRecord {
        names: 1,
        read: Some(Wall::from_nanos(13)),
        tried: Some(Wall::from_nanos(17)),
        failure: Some(accounts::ReadFailure::Refused { status: 429 }),
        left_out: 7,
    };
    let empty = AccountList { read: None, tried: None, failure: None, left_out: 0 };
    [
        (false, None, None),
        (false, Some(full), None),
        (true, None, Some(empty)),
        (
            true,
            Some(full),
            Some(AccountList { read: full.read, tried: full.tried, failure: full.failure, left_out: full.left_out }),
        ),
    ]
}
fn listed_records(record: Option<accounts::ListRecord>) -> Vec<accounts::Stored> {
    let mut records = mixed();
    for row in &mut records {
        if let accounts::Stored::Account { list, .. } = row {
            *list = record;
        }
    }
    records
}

#[test]
fn a_hosts_program_email_is_kept_and_marks_the_holders_accounts() {
    use jig_domain_link::{Login, LoginState, SourceName};
    const HOST: Token = Token::new(77);
    const WATCHER: Token = Token::new(78);
    const OTHER_HOST: Token = Token::new(79);
    let (mut core, mut env) = fixture(program_records(accounts::Holder::Party(ALICE)));
    program_host(&mut core, &env, 0, HOST);
    drop(watch_outputs(
        &mut core,
        &env.limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: WATCHER,
            sign_in: ALICE_SIGN_IN,
            subject: Watched::Accounts,
            window: window(),
        }),
    ));
    drop(watch_outputs(
        &mut core,
        &env.limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: WATCHER }),
    ));
    drop(finish_watch_outputs(&mut core, &env.limits));
    assert!(core.watches.subject_marks().is_empty());
    env.wall = Wall::from_nanos(1);
    let email = b"you@example.com".as_slice();
    let out = step(
        &mut core,
        &env,
        CoreEvent::Fleet(fleet::Event::Logins {
            channel: HOST,
            logins: Box::new([Login {
                name: SourceName::new(b"program").expect("fixture source"),
                state: LoginState::Usable,
                email: Some(email.into()),
            }]),
        }),
    );
    let expected = accounts::AccountFact {
        kind: accounts::KIND_EMAIL,
        label: Box::new([]),
        value: accounts::FactValue::Text(email.into()),
        seen: env.wall,
        source: Some(FIRST_SOURCE),
        origin: accounts::ORIGIN_PROGRAM,
    };
    assert_eq!(core.accounts.account_facts(OWN), core::slice::from_ref(&expected));
    let mut saved = None;
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Accounts(accounts::Stored::Facts {
            account: OWN,
            facts,
        })))) = request
        {
            assert!(saved.replace(facts.as_ref()).is_none(), "one facts write");
        }
    }
    assert_eq!(saved, Some(core::slice::from_ref(&expected)));
    let subject = core.flights.named_watch(WATCHER).expect("accounts watch").subject;
    assert!(core.watches.subject_marks().contains(&subject));
    assert_eq!(document(&core, &env, ALICE).accounts.get(0).expect("holder account").number, OWN);
    for (state, email) in [(LoginState::NotSignedIn, None), (LoginState::Usable, None)] {
        drop(step(
            &mut core,
            &env,
            CoreEvent::Fleet(fleet::Event::Logins {
                channel: HOST,
                logins: Box::new([Login { name: SourceName::new(b"program").expect("fixture source"), state, email }]),
            }),
        ));
        assert_eq!(core.accounts.account_facts(OWN), core::slice::from_ref(&expected));
    }
    drop(step(&mut core, &env, CoreEvent::Fleet(fleet::Event::Lost { channel: HOST })));
    core.reclaim();
    program_host(&mut core, &env, 1, OTHER_HOST);
    env.wall = Wall::from_nanos(2);
    let later = b"other-host@example.com".as_slice();
    drop(step(
        &mut core,
        &env,
        CoreEvent::Fleet(fleet::Event::Logins {
            channel: OTHER_HOST,
            logins: Box::new([Login {
                name: SourceName::new(b"program").expect("fixture source"),
                state: LoginState::Usable,
                email: Some(later.into()),
            }]),
        }),
    ));
    assert_eq!(
        core.accounts.account_facts(OWN),
        [accounts::AccountFact { value: accounts::FactValue::Text(later.into()), seen: env.wall, ..expected }]
    );
}

fn program_host(core: &mut Core, env: &Env<Limits>, worker: u32, channel: Token) {
    drop(step(
        core,
        env,
        CoreEvent::Fleet(fleet::Event::Hello {
            worker,
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        }),
    ));
    assert!(core.fleet.program_logins(channel).is_some(), "host admitted");
}

#[test]
fn restored_account_facts_follow_registration_and_audience() {
    use accounts::{AccountFact, FactValue as V, FactWindow};
    let rows = [
        (1, V::Text(b"you@example.com".as_slice().into()), 1, true, false),
        (2, V::Text(vec![b'n'; 255].into()), 2, true, false),
        (3, V::Text(b"Plan".as_slice().into()), 3, true, true),
        (4, V::Text(b"Workspace".as_slice().into()), 4, true, true),
        (5, V::Instant(Wall::from_nanos(131)), 5, true, false),
        (6, V::Instant(Wall::from_nanos(133)), 6, true, false),
        (
            7,
            V::Window(FactWindow {
                length: Some(Duration::from_nanos(137)),
                used: Some(10_000),
                resets: Some(Wall::from_nanos(139)),
                state: 3,
            }),
            6,
            true,
            true,
        ),
        (8, V::Text(b"future kind".as_slice().into()), 1, false, false),
        (1, V::Text(b"future origin".as_slice().into()), 7, false, false),
        (7, V::Window(FactWindow { length: None, used: None, resets: None, state: 4 }), 6, false, false),
    ];
    for (kind, value, origin, registered, account_audience) in rows {
        let fact = AccountFact {
            kind,
            label: vec![b'l'; 32].into(),
            value,
            seen: Wall::from_nanos(149),
            source: Some(FIRST_SOURCE),
            origin,
        };
        // A current deployment owner who is not a configured first owner reads only account kinds too.
        for bob_role in [people::Role::Member, people::Role::Owner] {
            let mut records = mixed();
            records.push(accounts::Stored::Facts { account: OWN, facts: Box::new([fact.clone()]) });
            records.push(accounts::Stored::Facts { account: DEPLOYMENT, facts: Box::new([fact.clone()]) });
            let roles = Box::new([
                people::Holding { person: ALICE, role: people::Role::Owner },
                people::Holding { person: BOB, role: bob_role },
            ]);
            let (core, mut env) = fixture_with_roles(records, roles);
            // A whole fact is independent of the document's text and line limits.
            env.limits.documents.text_bytes = 1;
            env.limits.documents.lines = 1;
            let line = AccountFactLine { fact: fact.clone(), rate: None };
            let expected = if registered { core::slice::from_ref(&line) } else { &[] };
            let own = document(&core, &env, ALICE);
            assert_eq!(own.accounts.get(0).unwrap().facts.as_slice(), expected, "{kind}, {origin}");
            assert_eq!(core.accounts.account_facts(OWN), core::slice::from_ref(&fact));
            assert_eq!(core.accounts.account_facts(DEPLOYMENT), core::slice::from_ref(&fact));
            for (reader, shown) in [(ALICE, registered), (BOB, account_audience)] {
                let Document::Deployment(doc) =
                    make(&core, &env.limits, reader, &Subject::Deployment, &window(), env.wall).unwrap()
                else {
                    panic!("deployment")
                };
                assert_eq!(
                    doc.accounts.get(0).unwrap().facts.as_slice(),
                    if shown { core::slice::from_ref(&line) } else { &[] },
                    "{kind}, {origin}, {reader}, {bob_role:?}"
                );
                assert!(!doc.cut);
                assert!(!doc.accounts.get(0).unwrap().cut);
            }
        }
    }
}
