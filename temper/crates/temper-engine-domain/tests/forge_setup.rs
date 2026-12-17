//! Keyed setup and the deployment document through the real core (domain/routing.md, 1).
#![cfg(test)]
#![expect(clippy::disallowed_methods, reason = "ordinary test assertions inspect captured requests")]
#![expect(clippy::match_like_matches_macro, reason = "explicit test patterns; matches is banned by the subset")]
use engine::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request, StoreInput, StoreRequest};
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use step_start_fixture::{StartStore, config, limits, settle, signed_in_rows};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

temper_engine_step_kit::start_fixture!(temper_engine_domain);

#[path = "forge_setup/retired_tier.rs"]
mod retired_tier;

const SIGN_IN: u64 = 10;
const WATCHER: Token = Token::new(30);

fn signed_in(role: Option<people::Role>) -> (Domain, Env<Limits>) {
    signed_in_on(role, forge::Kind::Forgejo)
}
fn signed_in_on(role: Option<people::Role>, kind: forge::Kind) -> (Domain, Env<Limits>) {
    let mut config = config(1);
    config.forges = Box::new([forge::Configured {
        admin_connect: false,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        number: 1,
        kind,
        mode: forge::Mode::Owned,
        asked: true,
    }]);
    config.under_box = true;
    start(config, SignIn::Held(role))
}
enum SignIn {
    Held(Option<people::Role>),
    Absent,
}

fn start(config: engine::Config, sign_in: SignIn) -> (Domain, Env<Limits>) {
    use jig_domain_core::{self as core, CoreRecord, Record};
    let mut store = StartStore::new();
    if let SignIn::Held(role) = sign_in {
        let mut deployment = core::Counters::bootstrap(config.core.deployment, config.core.budgets).deployment();
        deployment.people = 1;
        deployment.sign_ins = SIGN_IN;
        for project in &config.core.seed_projects {
            deployment.projects = deployment.projects.max(u64::from(project.number));
            let value =
                core::policy_snapshot(&project.policy.policy, &project.policy.permissions, &project.policy.templates)
                    .unwrap();
            store.keep(engine::Record::Core(Record::People(people::Stored::Policy {
                project: project.number,
                name: project.name.clone(),
                value,
            })));
        }
        store.keep(engine::Record::Core(Record::Core(CoreRecord::Deployment(deployment))));
        for record in signed_in_rows(role, SIGN_IN) {
            store.keep(engine::Record::Core(Record::People(record)));
        }
    }
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let mut domain = Domain::new(config, &env.limits).unwrap();
    engine::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    (domain, env)
}

fn setup(key: u8) -> Event {
    Event::Party(PartyInput::Application {
        scope: people::ApplicationScope::Deployment,
        reply_to: ReplyTo::new(Token::new(90)),
        sign_in: SIGN_IN,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: engine::Application::Forge(forge::Ask::SetUp {
            forge: forge::Making::Kept(1),
            first: forge::SetUpFirst::Empty {
                playground: false,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
            },
        }),
    })
}
fn connection(domain: &mut Domain, env: &Env<Limits>, state: forge::Connection) {
    engine::try_step(domain, env, Event::Forge(Box::new(forge::Event::Connection { forge: 1, state }))).unwrap();
}
#[test]
fn a_keyed_setup_answers_the_client_and_the_same_key_replays_without_asking_the_box() {
    let (mut domain, env) = signed_in(Some(people::Role::Owner));
    connection(&mut domain, &env, forge::Connection::NotSetUp);
    engine::try_step(&mut domain, &env, setup(1)).unwrap();
    let requests = settle(&mut domain, &env);
    let [
        Request::SetUp {
            forge: 1,
            request,
            first: forge::SetUpFirst::Empty { playground: false, sample: false, org, repository },
        },
    ] = requests.as_ref()
    else {
        panic!("one setup ask: {requests:?}")
    };
    assert_eq!((org.as_ref(), repository.as_ref()), (b"work".as_slice(), b"hello".as_slice()));
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::SetUpAnswered {
            forge: 1,
            request: *request,
            answer: forge::SetUpAnswer::SettingUp,
        })),
    )
    .unwrap();
    let expected = Request::Party(PartyRequest::Deliver(Delivery::Application {
        to: ReplyTo::new(Token::new(90)),
        outcome: Some(engine::ApplicationAnswer::SetUp(forge::SetUpAnswer::SettingUp)),
    }));
    assert_eq!(settle(&mut domain, &env).as_ref(), [expected]);
    engine::try_step(&mut domain, &env, setup(1)).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(Token::new(90)),
            outcome: Some(engine::ApplicationAnswer::SetUp(forge::SetUpAnswer::SettingUp)),
        }))]
    );
}
fn watch() -> Event {
    watch_subject(0)
}

fn watch_subject(subject: u64) -> Event {
    Event::Party(PartyInput::Watch {
        watcher: WATCHER,
        sign_in: SIGN_IN,
        subject: jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Deployment,
            connector: 0,
            subject: Token::new(subject),
        },
        window: jig_domain_core::documents::Window { rows: 1, after: None },
    })
}
#[test]
fn the_deployment_owner_watches_forges_again_after_a_connection_changes() {
    let (mut domain, env) = signed_in(Some(people::Role::Owner));
    connection(&mut domain, &env, forge::Connection::NotSetUp);
    engine::try_step(&mut domain, &env, watch()).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Forges {
            playground_revision: 0,
            watcher: WATCHER,
            forges: forge::Forges { full: Box::new([]), rows: Box::new([row(forge::Connection::NotSetUp)]) },
        }))]
    );
    engine::try_step(&mut domain, &env, Event::Party(PartyInput::Delivered { watcher: WATCHER })).unwrap();
    connection(&mut domain, &env, forge::Connection::SettingUp { step: Some(forge::SetUpStep::Prepare) });
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Forges {
            playground_revision: 0,
            watcher: WATCHER,
            forges: forge::Forges {
                full: Box::new([]),
                rows: Box::new([row(forge::Connection::SettingUp { step: Some(forge::SetUpStep::Prepare) })])
            },
        }))]
    );
    engine::try_step(&mut domain, &env, Event::Party(PartyInput::Delivered { watcher: WATCHER })).unwrap();
    engine::try_step(&mut domain, &env, Event::Forge(Box::new(forge::Event::BoxClosed))).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Forges {
            playground_revision: 0,
            watcher: WATCHER,
            forges: forge::Forges {
                full: Box::new([]),
                rows: Box::new([forge::Row {
                    catching_up: None,
                    starts_with: forge::StartsWith::Repository,
                    makings: Box::new([]),
                    host: Box::new([]),
                    number: 1,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Owned,
                    connection: forge::Connection::SetUpFailed { why: b"the box closed the pipe".as_slice().into() },
                    failed: Some(forge::FailedStep::Prepare),
                    fetched: None,
                    offer: forge::Offer::NotUnderTheBox,
                    first: None,
                    installation_revision: 0,
                    installations: Box::new([]),
                    ended: None,
                    app: None,
                    web: None,
                    repositories: Box::new([]),
                    owned: None,
                    admin: false,
                    read_only: false,
                    ended_stop: None,
                }])
            },
        }))]
    );
}
#[test]
fn a_party_without_a_deployment_role_cannot_watch_forges_or_ask_the_box() {
    let (mut domain, env) = signed_in(None);
    engine::try_step(&mut domain, &env, watch()).unwrap();
    let requests = settle(&mut domain, &env);
    let [Request::Party(PartyRequest::WatchRefused { watcher: WATCHER, .. })] = requests.as_ref() else {
        panic!("deployment watch refused: {requests:?}")
    };
    engine::try_step(&mut domain, &env, setup(1)).unwrap();
    for request in settle(&mut domain, &env) {
        if let Request::SetUp { .. } | Request::Bound { .. } = request {
            panic!("a party without a deployment role never reaches the box")
        }
    }
}

#[test]
fn any_deployment_role_can_watch_bases() {
    for role in [people::Role::Observer, people::Role::Member, people::Role::Maintainer, people::Role::Owner] {
        let (mut domain, env) = signed_in(Some(role));
        engine::try_step(&mut domain, &env, watch_subject(engine::BASES_SUBJECT)).unwrap();
        assert_eq!(
            settle(&mut domain, &env).as_ref(),
            [Request::Party(PartyRequest::Deliver(Delivery::Bases { watcher: WATCHER, rows: Box::default() }))],
            "deployment role {role:?}"
        );
    }
}

#[test]
fn a_party_without_a_deployment_role_cannot_watch_bases() {
    let (mut domain, env) = signed_in(None);
    engine::try_step(&mut domain, &env, watch_subject(engine::BASES_SUBJECT)).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::WatchRefused {
            watcher: WATCHER,
            why: jig_domain_core::WatchRefusal::NotAllowed
        })]
    );
}

fn row(connection: forge::Connection) -> forge::Row {
    forge::Row {
        catching_up: None,
        starts_with: forge::StartsWith::Repository,
        makings: Box::new([]),
        host: Box::new([]),
        number: 1,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Owned,
        connection,
        failed: None,
        fetched: None,
        offer: forge::Offer::Offered,
        first: None,
        installation_revision: 0,
        installations: Box::new([]),
        ended: None,
        app: None,
        web: None,
        repositories: Box::new([]),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    }
}

fn public_request(ask: forge::Ask, carried: Option<jig_domain_core::Carried>) -> Event {
    Event::Party(PartyInput::Application {
        // Public forge operations must be admitted on deployment even when a caller names a project.
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(90)),
        sign_in: SIGN_IN,
        key: [44; 16],
        digest: [44; 32],
        carried,
        request: engine::Application::Forge(ask),
    })
}
#[test]
fn public_connect_preserves_the_admitted_owner_and_carry_then_root_orders_its_erase() {
    let (mut domain, env) = signed_in_on(Some(people::Role::Owner), forge::Kind::GitHub);
    let carried = jig_domain_core::Carried { number: 1_u64 << 63_u32, digest: [73; 32] };
    engine::try_step(
        &mut domain,
        &env,
        public_request(
            forge::Ask::Connect {
                forge: forge::Making::Kept(1),
                how: forge::How::GitHubApp { app: core::num::NonZeroU64::new(7).unwrap(), read_only: false },
            },
            Some(carried),
        ),
    )
    .unwrap();
    let requests = settle(&mut domain, &env);
    let [Request::Connect { forge: 1, request, how: forge::How::GitHubApp { app, .. }, carried: value }] =
        requests.as_ref()
    else {
        panic!("connect: {requests:?}")
    };
    assert_eq!((app.get(), *value), (7, carried));
    let request = *request;
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::ConnectAnswered {
            forge: 1,
            request,
            answer: forge::ConnectAnswer::Connecting,
        })),
    )
    .unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(Token::new(90)),
            outcome: Some(engine::ApplicationAnswer::Connect(forge::ConnectAnswer::Connecting))
        }))]
    );
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::ConnectEnded {
            stop: None,
            why: None,
            forge: 1,
            request,
            connected: false,
        })),
    )
    .unwrap();
    assert_eq!(settle(&mut domain, &env).as_ref(), [Request::EraseCarried { number: carried.number }]);
}
#[test]
fn public_install_defers_the_keyed_answer_until_its_run_answers() {
    let (mut domain, env) = signed_in_on(Some(people::Role::Owner), forge::Kind::GitHub);
    connection(&mut domain, &env, forge::Connection::Connected { id: 1, login: Box::from(b"app[bot]".as_slice()) });
    engine::try_step(&mut domain, &env, public_request(forge::Ask::Install { forge: 1, back: None }, None)).unwrap();
    let requests = settle(&mut domain, &env);
    let [Request::Install { forge: 1, request, back: None }] = requests.as_ref() else {
        panic!("install: {requests:?}")
    };
    let answer = forge::InstallAnswer::Link(Box::from(b"http://fake/install".as_slice()));
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::InstallAnswered {
            stopped: None,
            forge: 1,
            request: *request,
            answer: answer.clone(),
        })),
    )
    .unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(Token::new(90)),
            outcome: Some(engine::ApplicationAnswer::Install(answer))
        }))]
    );
}

#[test]
fn public_connect_refuses_other_deployment_roles_and_names_their_carry_unused_once() {
    for role in [people::Role::Member, people::Role::Maintainer, people::Role::Observer] {
        let (mut domain, env) = signed_in_on(Some(role), forge::Kind::GitHub);
        let carried = jig_domain_core::Carried { number: 1_u64 << 63_u32, digest: [73; 32] };
        engine::try_step(
            &mut domain,
            &env,
            public_request(
                forge::Ask::Connect {
                    forge: forge::Making::Kept(1),
                    how: forge::How::GitHubApp { app: core::num::NonZeroU64::new(7).unwrap(), read_only: false },
                },
                Some(carried),
            ),
        )
        .unwrap();
        let requests = settle(&mut domain, &env);
        assert!(!requests.iter().any(|r| if let Request::Connect { .. } = r { true } else { false }));
        assert_eq!(
            requests
                .iter()
                .filter(|r| if let Request::Party(PartyRequest::Deliver(Delivery::CarriedUnused { number })) = r {
                    *number == carried.number
                } else {
                    false
                })
                .count(),
            1
        );
        assert!(requests.iter().any(|r| {
            if let Request::Party(PartyRequest::Deliver(Delivery::Application {
                outcome:
                    Some(engine::ApplicationAnswer::Connect(forge::ConnectAnswer::Refused(forge::ForgeRefusal::Role))),
                ..
            })) = r
            {
                true
            } else {
                false
            }
        }));
    }
}

#[test]
fn a_new_binding_answers_only_after_its_commit_is_durable() {
    let (mut domain, env) = start(config(7), SignIn::Absent);
    let token = Token::new(90);
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::Bind {
            request: token,
            address: b"Sam@example.com".as_slice().into(),
            subject: b"google-subject".as_slice().into(),
        })),
    )
    .unwrap();
    let mut out = Queue::uncapped();
    let mut committed = None;
    // A release pass may issue a commit; none may deliver its dependent answer.
    let binding = forge::Stored::Binding {
        address: b"sam@example.com".as_slice().into(),
        subject: b"google-subject".as_slice().into(),
    };
    for _ in 0_u32..8_u32 {
        engine::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            let Request::Store(StoreRequest::Commit { number, writes }) = request else {
                panic!("binding before durable commit: {request:?}");
            };
            assert!(writes.iter().any(|write| match write {
                engine::Write::Save(engine::Record::Forge { row }) => row.as_ref() == &binding,
                engine::Write::DropHistory { .. }
                | engine::Write::Output { .. }
                | engine::Write::DropTranscript { .. }
                | engine::Write::Wires
                | engine::Write::Opening(_)
                | engine::Write::CopySettingsRevision(_)
                | engine::Write::Save(_)
                | engine::Write::Erase(_) => false,
            }));
            committed = Some(number);
        }
    }
    let number = committed.expect("binding commit issued");
    engine::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Bound { request: token, answer: forge::BindAnswer::Bound }]
    );
}

#[test]
fn whose_returns_the_live_person_and_none_after_sign_out_or_for_an_unknown_sign_in() {
    const DESTINATION: Token = Token::new(91);
    let (mut domain, env) = signed_in(Some(people::Role::Owner));
    engine::try_step(
        &mut domain,
        &env,
        Event::Party(PartyInput::Whose { reply_to: ReplyTo::new(DESTINATION), sign_in: SIGN_IN }),
    )
    .unwrap();
    let requests = settle(&mut domain, &env);
    let [
        Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            to: destination,
            reply: people::Reply::Signer(Some(signer)),
        })),
    ] = requests.as_ref()
    else {
        panic!("one live signer: {requests:?}")
    };
    assert_eq!(*destination, ReplyTo::new(DESTINATION));
    assert_eq!(signer.kind, people::Kind::Person);
    assert_eq!(signer.identity.key, people::IdentityKey { provider: 0, subject: b"owner".as_slice().into() });
    engine::try_step(
        &mut domain,
        &env,
        Event::Party(PartyInput::SignOut { reply_to: ReplyTo::new(DESTINATION), sign_in: SIGN_IN }),
    )
    .unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            to: ReplyTo::new(DESTINATION),
            reply: people::Reply::SignedOut
        }))]
    );
    for sign_in in [SIGN_IN, SIGN_IN + 1] {
        engine::try_step(
            &mut domain,
            &env,
            Event::Party(PartyInput::Whose { reply_to: ReplyTo::new(DESTINATION), sign_in }),
        )
        .unwrap();
        assert_eq!(
            settle(&mut domain, &env).as_ref(),
            [Request::Party(PartyRequest::Deliver(Delivery::WebReply {
                to: ReplyTo::new(DESTINATION),
                reply: people::Reply::Signer(None)
            }))]
        );
    }
}

fn admin_root(role: Option<people::Role>) -> (Domain, Env<Limits>) {
    let mut config = config(1);
    config.forges = Box::new([forge::Configured {
        admin_connect: true,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        number: 1,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Managed,
        asked: false,
    }]);
    start(config, SignIn::Held(role))
}
fn admin_first() -> forge::FirstAsk {
    forge::FirstAsk {
        org: b"work".as_slice().into(),
        repository: b"hello".as_slice().into(),
        label: b"docker".as_slice().into(),
    }
}
#[test]
fn admin_connect_routes_the_whole_how_and_erases_at_both_ends() {
    for first in [None, Some(admin_first())] {
        for connected in [false, true] {
            let (mut domain, env) = admin_root(Some(people::Role::Owner));
            let previous = forge::Connection::Stopped { reason: b"previous end".as_slice().into() };
            connection(&mut domain, &env, previous.clone());
            let carried = jig_domain_core::Carried { number: 1_u64 << 63_u32, digest: [73; 32] };
            let how = forge::How::ForgejoAdmin { first: first.clone() };
            engine::try_step(
                &mut domain,
                &env,
                public_request(forge::Ask::Connect { forge: forge::Making::Kept(1), how: how.clone() }, Some(carried)),
            )
            .unwrap();
            let requests = settle(&mut domain, &env);
            let [Request::Connect { forge: 1, request, how: actual, carried: value }] = requests.as_ref() else {
                panic!("admin connect: {requests:?}")
            };
            assert_eq!((actual, *value), (&how, carried));
            assert_eq!(domain.forge_connection(1), forge::Connection::Connecting);
            assert_eq!(
                domain.forges().rows[0].first,
                first.clone().map(|first| forge::First {
                    playground: false,
                    sample: false,
                    org: first.org,
                    repository: first.repository,
                    state: forge::FirstState::Making,
                    label: first.label,
                })
            );
            let request = *request;
            engine::try_step(
                &mut domain,
                &env,
                Event::Forge(Box::new(forge::Event::ConnectAnswered {
                    forge: 1,
                    request,
                    answer: forge::ConnectAnswer::Connecting,
                })),
            )
            .unwrap();
            settle(&mut domain, &env);
            let state = forge::Connection::Connected { id: 1, login: b"bot".as_slice().into() };
            let why = if connected {
                connection(&mut domain, &env, state.clone());
                engine::try_step(
                    &mut domain,
                    &env,
                    Event::Forge(Box::new(forge::Event::FirstMade { forge: 1, id: 42 })),
                )
                .unwrap();
                None
            } else {
                engine::try_step(
                    &mut domain,
                    &env,
                    Event::Forge(Box::new(forge::Event::FirstFailed { forge: 1, step: forge::CreateStep::File })),
                )
                .unwrap();
                Some(Box::from(b"making work/hello: File (Refused)".as_slice()))
            };
            engine::try_step(
                &mut domain,
                &env,
                Event::Forge(Box::new(forge::Event::ConnectEnded {
                    stop: None,
                    forge: 1,
                    request,
                    connected,
                    why: why.clone(),
                })),
            )
            .unwrap();
            assert_eq!(settle(&mut domain, &env).as_ref(), [Request::EraseCarried { number: carried.number }]);
            assert_eq!(domain.forge_connection(1), if connected { state } else { previous });
            assert_eq!(domain.forges().rows[0].ended, why);
            assert_eq!(
                domain.forges().rows[0].first.as_ref().map(|first| first.state),
                first.as_ref().map(|_| if connected {
                    forge::FirstState::Made { id: 42 }
                } else {
                    forge::FirstState::Failed { step: forge::CreateStep::File }
                })
            );
        }
    }
}
#[test]
fn tokens_connect_and_replace_route_the_carried_value_and_erase_at_both_ends() {
    for (kind, ask) in [
        (forge::Kind::Forgejo, forge::Ask::Connect { forge: forge::Making::Kept(1), how: forge::How::ForgejoTokens }),
        (forge::Kind::Forgejo, forge::Ask::Replace { forge: 1 }),
        (forge::Kind::GitHub, forge::Ask::Replace { forge: 1 }),
    ] {
        for connected in [false, true] {
            let mut config = config(1);
            config.forges = Box::new([forge::Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: 1,
                kind,
                mode: forge::Mode::Connected,
                asked: false,
            }]);
            let (mut domain, env) = start(config, SignIn::Held(Some(people::Role::Owner)));
            let previous = forge::Connection::Stopped { reason: b"previous end".as_slice().into() };
            connection(&mut domain, &env, previous.clone());
            let carried = jig_domain_core::Carried { number: 1_u64 << 63_u32, digest: [73; 32] };
            engine::try_step(&mut domain, &env, public_request(ask.clone(), Some(carried))).unwrap();
            let requests = settle(&mut domain, &env);
            let request = match (&ask, requests.as_ref()) {
                (
                    forge::Ask::Connect { .. },
                    [Request::Connect { forge: 1, request, how: forge::How::ForgejoTokens, carried: value }],
                )
                | (forge::Ask::Replace { .. }, [Request::Replace { forge: 1, request, carried: value }]) => {
                    assert_eq!(*value, carried);
                    *request
                }
                _ => panic!("tokens connect or Replace: {requests:?}"),
            };
            assert_eq!(domain.forge_connection(1), forge::Connection::Connecting);
            engine::try_step(
                &mut domain,
                &env,
                Event::Forge(Box::new(forge::Event::ConnectAnswered {
                    forge: 1,
                    request,
                    answer: forge::ConnectAnswer::Connecting,
                })),
            )
            .unwrap();
            settle(&mut domain, &env);
            let state = forge::Connection::Connected { id: 1, login: b"bot".as_slice().into() };
            if connected {
                connection(&mut domain, &env, state.clone());
            }
            let why = if connected { None } else { Some(Box::from(b"check stopped".as_slice())) };
            engine::try_step(
                &mut domain,
                &env,
                Event::Forge(Box::new(forge::Event::ConnectEnded {
                    forge: 1,
                    request,
                    connected,
                    why: why.clone(),
                    stop: None,
                })),
            )
            .unwrap();
            assert_eq!(settle(&mut domain, &env).as_ref(), [Request::EraseCarried { number: carried.number }]);
            assert_eq!(domain.forge_connection(1), if connected { state } else { previous });
            assert_eq!(domain.forges().rows[0].ended, why);
            engine::try_step(
                &mut domain,
                &env,
                Event::Forge(Box::new(forge::Event::ConnectEnded {
                    forge: 1,
                    request,
                    connected,
                    why: None,
                    stop: None,
                })),
            )
            .unwrap();
            assert!(settle(&mut domain, &env).is_empty());
        }
    }
}
#[test]
fn admin_connect_role_refusals_deliver_the_carried_value_unused() {
    for role in [Some(people::Role::Member), Some(people::Role::Maintainer), Some(people::Role::Observer)] {
        let (mut domain, env) = admin_root(role);
        let carried = jig_domain_core::Carried { number: 1_u64 << 63_u32, digest: [73; 32] };
        engine::try_step(
            &mut domain,
            &env,
            public_request(
                forge::Ask::Connect { forge: forge::Making::Kept(1), how: forge::How::ForgejoAdmin { first: None } },
                Some(carried),
            ),
        )
        .unwrap();
        let requests = settle(&mut domain, &env);
        assert!(
            requests
                .contains(&Request::Party(PartyRequest::Deliver(Delivery::CarriedUnused { number: carried.number })))
        );
        assert!(requests.contains(&Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(Token::new(90)),
            outcome: Some(engine::ApplicationAnswer::Connect(forge::ConnectAnswer::Refused(forge::ForgeRefusal::Role))),
        }))));
        assert!(!requests.iter().any(|r| if let Request::Connect { .. } = r { true } else { false }));
    }
}

// Include permission mappings and a real template override in the admission
// fixture: permissions and template overrides count beside authority.
fn seed_with_landing() -> engine::Config {
    use jig_domain_authority as authority;
    use jig_domain_tasks as tasks;
    let mut configured = config(1);
    configured.core.defaults.templates = Box::new([jig_domain_core::Template {
        cadence: None,
        name: None,
        resources: Box::new([]),
        number: 1,
        shown: b"goal".as_slice().into(),
        executor: people::TemplateExecutor::Chosen,
        contract: tasks::Contract::Report { words: 32 },
        shallower: 1,
        budget: people::TemplateBudget::Given,
        deadline: people::TemplateDeadline::Given,
        tracked: Some(1),
        flags: tasks::Flags {
            ended_by: tasks::EndedBy::Result,
            conversation: false,
            listed: true,
            retention: tasks::Retention::Kept,
        },
        label: 1,
        grace: None,
        llm: None,
    }]);
    configured.core.seed_projects[0].policy.templates = Box::new([people::TemplateOverride {
        template: 1,
        executor: None,
        budget: None,
        deadline: None,
        priority: Some(2),
    }]);
    let mut projects: skein_lib::Map<u32, Box<[engine::LandingRule]>> = skein_lib::Map::with_capacity(1);
    projects
        .insert(
            1,
            Box::new([engine::LandingRule {
                sets: Box::new([]),
                connector: 0,
                kind: 4,
                pattern: authority::Pattern {
                    segments: Box::new([b"branch".as_slice().into()]),
                    last: authority::Last::Exact(b"main".as_slice().into()),
                },
                enforce: true,
                ci: false,
                up_to_date: true,
                pull_request: true,
                gates: Box::new([]),
                approvals: Box::new([]),
            }]),
        )
        .unwrap();
    configured.kinds_stock = engine::landing_stock(&[], &projects, 1, 4);
    configured
}

fn seed_bytes(policy: &jig_domain_core::ConfiguredPolicy) -> u64 {
    people::policy_bytes(
        &jig_domain_core::policy_snapshot(&policy.policy, &policy.permissions, &policy.templates).unwrap(),
    )
    .unwrap()
}

#[test]
fn a_seed_policy_past_its_bytes_refuses_before_core_construction() {
    let configured = seed_with_landing();
    let mut limits = limits();
    let bytes = seed_bytes(&configured.core.seed_projects[0].policy);
    limits.policy_bytes = bytes.checked_sub(1).unwrap();
    assert!(!configured.core.seed_projects[0].policy.permissions.is_empty());
    assert!(!configured.core.seed_projects[0].policy.templates.is_empty());
    assert_eq!(
        engine::refused(configured, &limits).as_ref(),
        [engine::Refused::Policy { project: 1, bytes: Some(bytes) }]
    );
}

#[test]
fn landing_rules_add_no_bytes_to_a_seed_policy() {
    let mut limits = limits();
    limits.policy_bytes = seed_bytes(&seed_with_landing().core.seed_projects[0].policy);
    assert!(engine::refused(seed_with_landing(), &limits).is_empty());
    Domain::new(seed_with_landing(), &limits).expect("seed policy at its exact bound constructs the root");
}

#[test]
fn public_accept_defers_the_keyed_answer_until_the_verified_installation_is_kept() {
    let (mut domain, env) = signed_in_on(Some(people::Role::Owner), forge::Kind::GitHub);
    connection(&mut domain, &env, forge::Connection::Connected { id: 1, login: b"app[bot]".as_slice().into() });
    let installation = ::core::num::NonZeroU64::new(22).unwrap();
    engine::try_step(&mut domain, &env, public_request(forge::Ask::Accept { forge: 1, installation }, None)).unwrap();
    let requests = settle(&mut domain, &env);
    let [Request::Accept { forge: 1, request, installation: id }] = requests.as_ref() else {
        panic!("accept: {requests:?}")
    };
    assert_eq!(*id, installation);
    let answer = forge::AcceptAnswer::Accepted { installation: 22 };
    engine::try_step(
        &mut domain,
        &env,
        Event::Forge(Box::new(forge::Event::AcceptAnswered {
            forge: 1,
            request: *request,
            answer: answer.clone(),
            stopped: None,
        })),
    )
    .unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(Token::new(90)),
            outcome: Some(engine::ApplicationAnswer::Accept(answer)),
        }))]
    );
}
