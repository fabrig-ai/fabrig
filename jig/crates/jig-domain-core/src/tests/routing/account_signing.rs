//! A party's sign-in and sign-out, admitted by people, reach the accounts' component as the core's
//! root outputs, and the component's answers reach the accounts child and the party's outcome
//! (`domain/people/acts.md`, 1; `domain/accounts.md`, 3.3 and section 5).
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_link::{Form, Membership, Scheme};

const PARTY: accounts::Holder = accounts::Holder::Party(1);
const SIGN_IN: u64 = 9;

/// A provider offering a sign-in, room for two runtime accounts, and person 1
/// signed in.
fn signing_core() -> (Core, Env<Limits>) {
    let mut limits = limits();
    limits.accounts.accounts = 2;
    let mut config = config(73);
    config.defaults.workers = Box::new([]);
    let offers = accounts::Offers { sign_in: true, key: true, programs: Box::new([]) };
    config.settings.llm_providers = accounts::Providers {
        providers: Box::new([accounts::Provider {
            list: None,
            name: b"Fake".as_slice().into(),
            signed_in_plan: true,
            manage_usage: Some(b"https://usage.example/".as_slice().into()),
            number: 3,
            offers,
        }]),
    };
    let mut core = seeded_core(config, &limits).expect("fixture core configuration");
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    signed_in(&mut core, &env);
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    (core, env)
}
fn signed_in(core: &mut Core, env: &Env<Limits>) {
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
        login: b"party".as_slice().into(),
        name: b"A Party".as_slice().into(),
    };
    let env = env.with(env.limits.people);
    let mut out = Queue::uncapped();
    let person = people::Stored::Person { number: 1, identity: identity.clone() };
    people::step(&mut core.people, &env, people::Event::Restore { record: person }, &mut out);
    finish_people(&mut core.people, &env);
    let reply_to = ReplyTo::new(Token::new(100));
    let kind = people::Kind::Person;
    people::step(
        &mut core.people,
        &env,
        people::Event::SignedIn { until: None, held: None, reply_to, person: 1, sign_in: SIGN_IN, identity, kind },
        &mut out,
    );
    assert_eq!(core.people.person(SIGN_IN, env.now, env.wall), Some(1));
}
fn ask(key: u8, ask: jig_domain_people::PartyIntent) -> CoreEvent {
    let reply_to = ReplyTo::new(Token::new(u64::from(key)));
    CoreEvent::Act {
        act: Box::new({
            let intent = ask;
            ops::Act {
                by: ops::Actor::Party { reply: reply_to, sign_in: SIGN_IN, key: [key; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
    }
}
/// The one ask, if any, the core makes of the accounts' component for one event, and the party's
/// outcome, if one is answered.
fn stepped(
    core: &mut Core,
    env: &Env<Limits>,
    event: CoreEvent,
) -> (Option<accounts::Request>, Option<people::Outcome>) {
    let mut out = step(core, env, event);
    let (mut asked, mut answered) = (None, None);
    while let Some(request) = out.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Now(now)) => {
                let Peer::Account(request) = now else { panic!("only the accounts' component is asked") };
                assert!(asked.replace(request).is_none(), "one ask: {asked:?}");
            }
            Output::Port(Request::Held(held)) => {
                let Peer::Party(crate::engine::party::Out::Reply { reply: people::Reply::Outcome(outcome), .. }) = held
                else {
                    panic!("only the party's outcome is held: {held:?}");
                };
                assert!(answered.replace(outcome).is_none(), "one outcome: {answered:?}");
            }
            Output::Port(Request::Write(_)) => {}
            Output::Port(Request::Ask(..) | Request::AskDecided(..)) | Output::Host(_) => {
                panic!("only the accounts' component is asked: {request:?}")
            }
        }
    }
    (asked, answered)
}

#[test]
fn account_sign_in_asks_the_component_through_the_accounts_port() {
    use crate::engine::{Engine, Peer, Request};

    let (core, env) = signing_core();
    let mut engine = Engine::from_core(core);
    let sign_in = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        ops::Op::AccountSignIn { holder: people::AccountHolder::Own, provider: 3 },
    );
    let mut out = Queue::uncapped();
    step_core_for_test(&mut engine, &env, ask(5, sign_in), &mut out);
    let mut asked = false;
    for output in &out {
        if let Request::Write(_) = output {
            continue;
        }
        let Request::Now(Peer::Account(accounts::Request::Signing(accounts::Signing::SignIn {
            source: 0,
            provider: 3,
        }))) = output
        else {
            panic!("sign-in asks the accounts component immediately: {output:?}");
        };
        assert!(!asked, "the sign-in asks once");
        asked = true;
    }
    assert!(asked, "the sign-in asks the accounts component");
}

#[test]
fn a_party_s_account_sign_in_is_answered_at_its_visit_and_sign_out_at_its_end() {
    let (mut core, env) = signing_core();
    let sign_in = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        ops::Op::AccountSignIn { holder: people::AccountHolder::Own, provider: 3 },
    );
    let (started, answered) = stepped(&mut core, &env, ask(5, sign_in));
    let Some(accounts::Request::Signing(accounts::Signing::SignIn { source, provider: 3 })) = started else {
        panic!("the component starts the provider's sign-in: {started:?}");
    };
    assert_eq!(answered, None, "the account sign-in waits for its visit");
    let address: Box<[u8]> = b"https://issuer.test/visit".as_slice().into();
    let visited = accounts::Event::Visited { source, address: address.clone() };
    assert_eq!(
        stepped(&mut core, &env, CoreEvent::Account(visited)),
        (None, Some(people::Outcome::AccountSignInStarted { source, address })),
        "the account sign-in is answered at its visit"
    );
    let signed_in = accounts::Event::SignedIn {
        source,
        subject: Box::from(&b"party"[..]),
        display: Box::from(&b"Party"[..]),
        declined: false,
        said: jig_domain_accounts::Said::default(),
    };
    assert_eq!(
        stepped(&mut core, &env, CoreEvent::Account(signed_in)),
        (Some(accounts::Request::Component(accounts::ToComponent::Want { account: source })), None),
        "its answer reaches the child, which wants the new source"
    );
    let ended = core.accounts.pop_ended().expect("the sign-in ended");
    assert_eq!(ended.source, source);
    let accounts::End::Made { account, declined: false } = ended.end else { panic!("made: {ended:?}") };
    assert_eq!(core.accounts.account(account).expect("made").holder(), PARTY);
    let sign_out = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        ops::Op::AccountSignOut { holder: people::AccountHolder::Own, source },
    );
    assert_eq!(
        stepped(&mut core, &env, ask(6, sign_out)),
        (Some(accounts::Request::Signing(accounts::Signing::SignOut { source })), None),
        "the party is answered once the component confirms"
    );
    assert!(core.accounts.source(source).is_none(), "the source is gone before the component confirms");
    let confirmed = CoreEvent::Account(accounts::Event::SignedOut { source, confirmed: true });
    assert_eq!(
        stepped(&mut core, &env, confirmed),
        (None, Some(people::Outcome::AccountSignedOut { confirmed: true, failed_hosts: Box::new([]) }))
    );
}

#[test]
fn a_value_is_in_no_committed_row() {
    const VALUE: &[u8] = b"raw-llm-key-value-never-committed";
    let (mut core, env) = signing_core();
    // This fixture's provider now offers both sign-in and LLM keys.
    let ask = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        ops::Op::AccountChange {
            holder: people::AccountHolder::Own,
            change: people::AccountChange::AddKey { provider: 3, join: None, digest: [7; 32] },
        },
    );
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Act {
            act: Box::new({
                let intent = ask.clone();
                ops::Act {
                    by: ops::Actor::Party { reply: ReplyTo::new(Token::new(90)), sign_in: SIGN_IN, key: [90; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: Some(Carrying::Key(Carried { number: 1_u64 << 63_u32, digest: [7; 32] })),
            models: Box::new([]),
        },
    );
    let mut source = None;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Account(accounts::Request::Signing(accounts::Signing::Keep {
                source: number, carried, ..
            })) = now
        {
            assert_eq!(carried, 1_u64 << 63_u32);
            source = Some(number);
        }
    }
    assert_eq!(core.flights.key_flights(), 1);
    let source = source.expect("the component keeps the LLM key");
    // A duplicate in flight releases only its own carried value and joins the
    // first request's answer; the original value remains owned by the keep.
    let mut duplicate = step(
        &mut core,
        &env,
        CoreEvent::Act {
            act: Box::new({
                let intent = ask.clone();
                ops::Act {
                    by: ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in: SIGN_IN, key: [90; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: Some(Carrying::Key(Carried { number: (1_u64 << 63_u32) + 1, digest: [7; 32] })),
            models: Box::new([]),
        },
    );
    let mut unused = 0_u32;
    while let Some(request) = duplicate.pop() {
        if let Output::Port(Request::Held(held)) = request {
            let Peer::Party(crate::engine::party::Out::CarriedUnused { number }) = held else {
                panic!("only the duplicate LLM key value is unused")
            };
            assert_eq!(number, (1_u64 << 63_u32) + 1);
            unused += 1;
        }
    }
    assert_eq!(unused, 1);
    assert_eq!(core.flights.key_flights(), 1);
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            account: source,
            generation: 1,
            valid: accounts::KEY_VALID,
            form: Form::Credential(Scheme::Key),
        })),
    );
    let mut saved = 0_u32;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(record))) = request {
            match record {
                Record::People(people::Stored::Answer { key, intent: retained, outcome, .. }) => {
                    saved += 1;
                    assert_eq!(*retained, ask.clone());
                    assert_eq!(outcome, people::Outcome::AccountKeyKept { source });
                    // The answer row's byte fields are the request key and the LLM key's
                    // digest. The raw value never crosses the core's input boundary.
                    let Some(ops::Op::AccountChange { change: people::AccountChange::AddKey { digest, .. }, .. }) =
                        retained.single()
                    else {
                        panic!("the retained LLM key ask")
                    };
                    for bytes in [key.key.as_slice(), digest.as_slice()] {
                        for window in bytes.windows(VALUE.len()) {
                            assert_ne!(window, VALUE);
                        }
                    }
                }
                Record::Accounts(accounts::Stored::Account { subject, display, .. }) => {
                    for bytes in [subject.as_ref(), display.as_ref()] {
                        for window in bytes.windows(VALUE.len()) {
                            assert_ne!(window, VALUE);
                        }
                    }
                }
                Record::Accounts(accounts::Stored::Source { name, .. } | accounts::Stored::Issued { name, .. }) => {
                    for window in name.windows(VALUE.len()) {
                        assert_ne!(window, VALUE);
                    }
                }
                Record::Accounts(accounts::Stored::Next { .. } | accounts::Stored::Facts { .. })
                | Record::Core(CoreRecord::Deployment(_)) => {}
                other @ (Record::Core(_) | Record::Tasks(_) | Record::People(_) | Record::Notes(_)) => {
                    panic!("unexpected saved row: {other:?}")
                }
            }
        }
    }
    assert_eq!(saved, 1);
    assert!((core.flights.key_flights() == 0) && !core.decision.key_input_pending());
}

#[test]
fn program_sign_out_routes_the_offline_member_result() {
    let (mut core, env) = signing_core();
    let mut providers = core.settings.configured().llm_providers.clone();
    providers.providers[0].offers.programs = Box::new([b"claude_code".as_slice().into()]);
    core.accounts = accounts::Domain::new(&env.limits.accounts, providers);
    let membership = Membership::new(
        Box::new([jig_domain_link::Member {
            number: 1,
            name: Box::from(b"offline".as_slice()),
            places: 4,
            withdrawn: false,
        }]),
        env.limits.fleet.configured_workers,
        env.limits.fleet.worker_name_bytes,
    )
    .expect("fixture membership");
    core.fleet.configure_workers(membership);
    for record in [
        accounts::Stored::Issued { number: 21, holder: PARTY, name: b"personal".as_slice().into(), signed_out: false },
        accounts::Stored::Account {
            list: None,
            number: 20,
            provider: 3,
            holder: PARTY,
            place: 0,
            uses: None,
            subject: Box::new([]),
            display: Box::new([]),
        },
        accounts::Stored::Source {
            account: 20,
            number: 21,
            place: 0,
            kind: accounts::Kind::Program,
            name: b"personal".as_slice().into(),
            held: None,
        },
    ] {
        drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Restore { record })));
    }
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    assert_eq!(
        stepped(
            &mut core,
            &env,
            ask(
                77,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Own,
                    ops::Op::AccountSignOut { holder: people::AccountHolder::Own, source: 21 }
                )
            )
        ),
        (
            None,
            Some(people::Outcome::AccountSignedOut {
                confirmed: false,
                failed_hosts: Box::new([people::AccountHostFailure {
                    name: b"offline".as_slice().into(),
                    why: people::AccountHostWhy::NotInContact
                }])
            })
        )
    );
}

#[test]
fn a_refresh_marks_the_accounts_documents_only_when_facts_change() {
    use crate::tests::documents::accounts_document::{account, fixture, source};
    const ACCOUNT: u32 = 20;
    const SOURCE: u32 = 21;
    const WATCHER: Token = Token::new(30);
    for (holder, watched) in [(PARTY, Watched::Accounts), (accounts::Holder::Deployment, Watched::Deployment)] {
        for (text, changes) in [(b"next@example.com".as_slice(), true), (b"first@example.com".as_slice(), false)] {
            let held = accounts::AccountFact {
                kind: accounts::KIND_EMAIL,
                label: Box::new([]),
                value: accounts::FactValue::Text(b"first@example.com".as_slice().into()),
                seen: Wall::from_nanos(1),
                source: Some(SOURCE),
                origin: accounts::ORIGIN_REFRESH,
            };
            let (mut core, mut env) = fixture(
                [
                    account(ACCOUNT, holder),
                    source(ACCOUNT, SOURCE, 0, accounts::Kind::SignIn),
                    accounts::Stored::Facts { account: ACCOUNT, facts: Box::new([held.clone()]) },
                ]
                .into(),
            );
            drop(watch_outputs(
                &mut core,
                &env.limits,
                CoreEvent::Party(crate::engine::party::In::Watch {
                    watcher: WATCHER,
                    sign_in: 10,
                    subject: watched.clone(),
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
            env.wall = Wall::from_nanos(2);
            let out = step(
                &mut core,
                &env,
                CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Refreshed {
                    account: SOURCE,
                    said: accounts::Said { email: Some(text.into()), name: None },
                })),
            );
            let subject = core.flights.named_watch(WATCHER).expect("accounts watch").subject;
            assert_eq!(core.watches.subject_marks().contains(&subject), changes, "{holder:?}");
            let mut saved = None;
            for request in &out {
                if let Output::Port(Request::Write(Write::Save(Record::Accounts(accounts::Stored::Facts {
                    facts,
                    ..
                })))) = request
                {
                    assert!(saved.replace(facts).is_none(), "one facts write");
                }
            }
            assert_eq!(saved.is_some(), changes);
            let expected = if changes {
                accounts::AccountFact { value: accounts::FactValue::Text(text.into()), seen: env.wall, ..held }
            } else {
                held
            };
            assert_eq!(
                core.accounts.account_facts(ACCOUNT),
                &[expected],
                "the holder's account keeps the final report"
            );
        }
    }
}

#[test]
fn another_holders_reserved_program_name_reaches_the_party() {
    let (mut core, env) = signing_core();
    let mut providers = core.settings.configured().llm_providers.clone();
    providers.providers[0].offers.programs = Box::new([b"claude_code".as_slice().into()]);
    core.accounts = accounts::Domain::new(&env.limits.accounts, providers);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Account(accounts::Event::Restore {
            record: accounts::Stored::Issued {
                number: 21,
                holder: accounts::Holder::Party(8),
                name: b"claude-6".as_slice().into(),
                signed_out: true,
            },
        }),
    ));
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    let declaration = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        ops::Op::AccountChange {
            holder: people::AccountHolder::Own,
            change: people::AccountChange::DeclareProgram {
                provider: 3,
                join: None,
                name: b"claude-6".as_slice().into(),
            },
        },
    );
    assert_eq!(
        stepped(&mut core, &env, ask(7, declaration)),
        (None, Some(people::Outcome::refused(people::Refusal::NameTaken)))
    );
}
