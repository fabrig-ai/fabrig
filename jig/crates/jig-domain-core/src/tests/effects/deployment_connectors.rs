//! Configured deployment connector references are supplied independently of their
//! owners' values (`client/domain/pages.md`, 7; `client/domain/root.md`, 6).
use crate::engine::{Peer, Request};
use crate::{documents::Deployment, tests::*};
use jig_domain_link::{EndpointBound, Hello, Login, LoginState, SourceFailure, SourceName};

fn source(connectors: &[u16], lines: u32) -> (Core, Limits) {
    let mut limits = limits();
    limits.connectors = u32::try_from(connectors.len()).unwrap();
    limits.documents.lines = lines;
    let mut config = config(71);
    config.defaults.workers = Box::new([crate::settings::WorkerSetting {
        number: 1,
        name: b"alpha".as_slice().into(),
        places: 1,
        digest: Some([7; 32]),
        withdrawn: false,
    }]);
    config.connectors = connectors.into();
    let mut core = seeded_core(config, &limits).expect("fixture core configuration");
    restore_key_account(&mut core, &limits, 0, 1, 1);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    let mut out = Queue::uncapped();
    for record in [
        people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                login: b"owner".as_slice().into(),
                name: b"A Person".as_slice().into(),
            },
        },
        people::Stored::Person {
            number: 2,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: Box::new([2]) },
                login: b"outsider".as_slice().into(),
                name: b"Another Person".as_slice().into(),
            },
        },
        people::Stored::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ] {
        people::step(&mut core.people, &env, people::Event::Restore { record }, &mut out);
        assert_eq!(out.pop(), None, "authentic deployment membership restored");
    }
    finish_people(&mut core.people, &env);
    assert_eq!(out.pop(), None);
    (core, limits)
}

#[expect(clippy::wildcard_enum_match_arm, reason = "ordinary proof helper receives a Deployment document")]
fn deployment(core: &Core, limits: &Limits) -> Deployment {
    match make(core, limits, 1, &Subject::Deployment, &window(), Wall::EPOCH).unwrap() {
        Document::Deployment(value) => *value,
        _ => panic!("deployment document"),
    }
}

fn assert_original_facts(before: &Deployment, after: &Deployment) {
    assert_eq!(after.hosts, before.hosts);
    assert_eq!(after.attempts, before.attempts);
    assert_eq!(after.accounts, before.accounts);
    assert_eq!(after.tasks, before.tasks);
    assert_eq!(after.workers, before.workers);
    assert_eq!(after.attempts_capacity, before.attempts_capacity);
    assert_eq!(after.waiting_attempts, before.waiting_attempts);
    assert_eq!(after.proposals, before.proposals);
    assert_eq!(after.projects, before.projects);
    assert_eq!(after.grace_bound, before.grace_bound);
    assert_eq!(after.hello_refusals, before.hello_refusals);
    assert_eq!(after.hosts_forgotten, before.hosts_forgotten);
    assert_eq!(after.hello_refusals_forgotten, before.hello_refusals_forgotten);
    assert_eq!(after.person_room_refusals, before.person_room_refusals);
    assert_eq!(after.person_room_refusals_forgotten, before.person_room_refusals_forgotten);
    assert_eq!(after.person_answer_retention, before.person_answer_retention);
    assert_eq!(after.task_room_refusals, before.task_room_refusals);
    assert_eq!(after.task_room_refusals_forgotten, before.task_room_refusals_forgotten);
    assert_eq!(after.cut, before.cut || after.connectors_cut);
}

#[test]
fn deployment_connector_references_keep_full_width_identifiers_and_configured_order_without_activity() {
    let (core, limits) = source(&[u16::MAX - 1, 9, 0, 1], 5);
    let value = deployment(&core, &limits);
    assert_eq!(value.connectors.as_slice(), &[u16::MAX - 1, 9, 0, 1]);
    assert_eq!(value.connectors.capacity(), 5);
    assert!(!value.connectors_cut);
    assert!(!value.cut);
    assert!(value.hosts.is_empty());
    assert!(value.attempts.is_empty());
    assert_eq!(value.tasks.used, 0);
    let (empty, empty_limits) = source(&[], 5);
    assert_original_facts(&deployment(&empty, &empty_limits), &value);
    assert!(core.people.identity(2).is_some());
    assert_eq!(core.people.role(2, people::DEPLOYMENT), None);
    assert_eq!(core.people.identity(3), None);
    assert_eq!(make(&core, &limits, 2, &Subject::Deployment, &window(), Wall::EPOCH), Err(Missing::NotAllowed));
    assert_eq!(make(&core, &limits, 3, &Subject::Deployment, &window(), Wall::EPOCH), Err(Missing::Unknown));
}

#[test]
fn deployment_supplied_empty_connector_registry_is_complete_and_reserves_whole_document_bytes() {
    let (core, limits) = source(&[], 3);
    let value = deployment(&core, &limits);
    assert!(value.connectors.is_empty());
    assert_eq!(value.connectors.capacity(), 3);
    assert!(!value.connectors_cut);
    assert!(!value.cut);
    let allocated = u64::try_from(size_of::<Document>()).unwrap()
        + List::<Host>::price(value.hosts.capacity()).unwrap()
        + List::<HostRun>::price(value.attempts.capacity()).unwrap()
        + List::<Account>::price(value.accounts.capacity()).unwrap()
        + List::<ProjectCapacity>::price(value.projects.capacity()).unwrap()
        + List::<HelloRefusalLine>::price(value.hello_refusals.capacity()).unwrap()
        + List::<people::CapacityRefusal>::price(value.person_room_refusals.capacity()).unwrap()
        + List::<tasks::CapacityRefusal>::price(value.task_room_refusals.capacity()).unwrap()
        + List::<u16>::price(value.connectors.capacity()).unwrap();
    assert!(List::<u16>::price(value.connectors.capacity()).unwrap() > 0);
    assert!(document_bound(&limits.documents).unwrap() >= allocated);
}

#[test]
fn deployment_connector_reference_loss_is_independent_and_included_in_the_aggregate_cut() {
    let (core, limits) = source(&[9, u16::MAX - 1, 1], 1);
    let value = deployment(&core, &limits);
    assert_eq!(value.connectors.as_slice(), &[9]);
    assert_eq!(value.connectors.capacity(), 1);
    assert!(value.connectors_cut);
    assert!(value.cut);
    let (empty, empty_limits) = source(&[], 1);
    let before = deployment(&empty, &empty_limits);
    assert!(!before.cut);
    assert_original_facts(&before, &value);
}

#[test]
fn deployment_complete_connector_registry_does_not_hide_original_refusal_history_loss_or_epoch() {
    let (mut core, limits) = source(&[u16::MAX - 1], 2);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet };
    let mut out = Queue::uncapped();
    for channel in [9, 10, 11] {
        fleet::step(
            &mut core.fleet,
            &env,
            fleet::Event::Hello {
                worker: 0,
                channel: Token::new(channel),
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds: fixtures::bounds(),
                    stop_bound: limits.fleet.grace,
                    slots: 1,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            },
            &mut out,
        );
        let Some(fleet::Request::Refuse { channel: refused, .. }) = out.pop() else {
            panic!("hello refused");
        };
        assert_eq!(refused, Token::new(channel));
        assert_eq!(out.pop(), None);
    }
    let value = deployment(&core, &limits);
    assert_eq!(value.connectors.as_slice(), &[u16::MAX - 1]);
    assert_eq!(value.connectors.capacity(), 2);
    assert!(!value.connectors_cut);
    assert!(value.cut);
    assert_eq!(value.hello_refusals_forgotten, 1);
    assert_eq!(value.hello_refusals.len(), 2);
    assert_eq!(value.hello_refusals.get(0).unwrap().channel, 11);
    assert_eq!(value.hello_refusals.get(1).unwrap().channel, 10);
    for row in &value.hello_refusals {
        assert_eq!(row.at, Wall::EPOCH);
        assert_eq!(row.slots, 1);
        assert_eq!(row.stop_bound, limits.fleet.grace);
        assert_eq!(row.why, fleet::HelloRefusal::StopBound { grace: limits.fleet.grace });
    }
}

#[test]
fn the_deployment_document_shows_the_last_fill_and_the_mark() {
    let (mut core, mut limits) = source(&[1], 2);
    limits.fill_mark = 9012;
    core.store.report_fill(6789);
    assert_eq!(deployment(&core, &limits).store, StoreFill { bytes: 6789, mark: 9012 });
}

#[test]
fn a_refused_hello_shows_its_agent_shortfall() {
    let (mut core, limits) = source(&[1], 2);
    let mut bounds = fixtures::bounds();
    bounds.endpoints = Box::new([EndpointBound { endpoint: 1, window: 8191, output: 1024 }]);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet };
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Hello {
            worker: 0,
            channel: Token::new(9),
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds,
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
        &mut out,
    );
    let Some(fleet::Request::Refuse { channel, .. }) = out.pop() else {
        panic!("hello refused");
    };
    assert_eq!(channel, Token::new(9));
    let value = deployment(&core, &limits);
    assert_eq!(
        value.hello_refusals.get(0).unwrap().why,
        fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Window { charter: 1, model: 0 } }
    );
}

fn waiting_account() -> (Core, Limits) {
    let (mut core, limits) = source(&[1], 2);
    let env = Env { now: Time::from_nanos(100_000_000_000), wall: Wall::from_nanos(1_000_000_000_000), limits };
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    drop(step(
        &mut core,
        &env,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Failed {
            account: 1,
            failure: accounts::Failure::Later { after: Some(Duration::from_secs(30)) },
        })),
    ));
    (core, limits)
}

#[test]
fn an_account_waiting_to_ask_again_carries_the_wall_it_asks_at() {
    let (core, limits) = waiting_account();
    let clock = DocumentClock { now: Time::from_nanos(110_000_000_000), wall: Wall::from_nanos(2_000_000_000_000) };
    let Document::Deployment(value) =
        make_with_clock(&core, &limits, 1, &Subject::Deployment, &window(), clock).unwrap()
    else {
        panic!("deployment document");
    };
    assert_eq!(
        value.accounts.get(0).unwrap().state,
        AccountState::Later { until: Some(Wall::from_nanos(1_030_000_000_000)) }
    );
}

#[test]
fn an_account_waiting_to_ask_again_keeps_its_wall_without_a_clock() {
    let (core, limits) = waiting_account();
    assert_eq!(
        deployment(&core, &limits).accounts.get(0).unwrap().state,
        AccountState::Later { until: Some(Wall::from_nanos(1_030_000_000_000)) }
    );
}

fn program_facts() -> (Core, Env<Limits>) {
    let (mut core, limits) = source(&[], 4);
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for record in [
        accounts::Stored::Issued {
            number: 11,
            holder: accounts::Holder::Party(1),
            name: b"personal".as_slice().into(),
            signed_out: false,
        },
        accounts::Stored::Account {
            list: None,
            number: 10,
            provider: 1,
            holder: accounts::Holder::Party(1),
            place: 0,
            uses: None,
            subject: Box::new([]),
            display: Box::new([]),
        },
        accounts::Stored::Source {
            account: 10,
            number: 11,
            place: 0,
            kind: accounts::Kind::Program,
            name: b"personal".as_slice().into(),
            held: None,
        },
    ] {
        drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Restore { record })));
    }
    drop(step(&mut core, &env, CoreEvent::Account(accounts::Event::Want)));
    drop(step(
        &mut core,
        &env,
        CoreEvent::Fleet(fleet::Event::Hello {
            channel: Token::new(17),
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: fixtures::bounds(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        }),
    ));
    (core, env)
}
#[test]
fn census_reports_replace_the_deployment_and_deliver_each_to_its_watcher() {
    let (mut core, limits) = watch_core();
    assert_eq!(deployment(&core, &limits).census, None);
    let watcher = Token::new(30);
    let first = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher,
            sign_in: 10,
            subject: Watched::Deployment,
            window: window(),
        }),
    );
    let Output::Port(Request::Held(held)) = &first[0] else { panic!("held deployment") };
    let Peer::Party(crate::engine::party::Out::Delivery { document, .. }) = held else { panic!("deployment delivery") };
    let Document::Deployment(value) = document.as_ref() else { panic!("deployment") };
    assert_eq!(value.census, None);
    for commit in [12, 13] {
        drop(watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Delivered { watcher })));
        let mut heads = List::with_capacity(1);
        heads.push(CensusHead { head: Some(3), rows: 5 }).unwrap();
        let mut keyspaces = List::with_capacity(1);
        keyspaces
            .push(CensusKeyspace {
                prefix: Box::new([1, 1, 10]),
                name: "tasks.milestones".into(),
                rows: 5,
                keys: 15,
                values: 25,
                heads,
                puts: 120,
                erases: 0,
                written: 6480,
            })
            .unwrap();
        let census = Box::new(StoreCensus { commit, since: 1, keyspaces });
        drop(watch_store_outputs(&mut core, &limits, crate::engine::store::In::Census(census.clone())));
        assert_eq!(deployment(&core, &limits).census, Some(census.clone()));
        let changed = finish_watch_outputs(&mut core, &limits);
        assert_eq!(changed.len(), 1, "each report marks the deployment");
        let Output::Port(Request::Held(held)) = &changed[0] else { panic!("held deployment") };
        let Peer::Party(crate::engine::party::Out::Delivery { watcher: delivered, document }) = held else {
            panic!("deployment delivery")
        };
        assert_eq!(*delivered, watcher);
        let Document::Deployment(value) = document.as_ref() else { panic!("deployment") };
        assert_eq!(value.census, Some(census));
    }
}

fn program_inventory(core: &mut Core, env: &Env<Limits>, state: LoginState) {
    drop(step(
        core,
        env,
        CoreEvent::Fleet(fleet::Event::Logins {
            channel: Token::new(17),
            logins: Box::new([Login { name: SourceName::new(b"personal").expect("source"), state, email: None }]),
        }),
    ));
}
#[test]
fn lost_host_facts_keep_the_configured_name() {
    let (mut core, env) = program_facts();
    drop(step(&mut core, &env, CoreEvent::Fleet(fleet::Event::Lost { channel: Token::new(17) })));
    let value = deployment(&core, &env.limits);
    assert_eq!(value.hosts.get(0).expect("lost host").name.as_deref(), Some(b"alpha".as_slice()));
}
#[test]
fn deployment_reports_the_current_program_inventory() {
    let (mut core, env) = program_facts();
    program_inventory(&mut core, &env, LoginState::Usable);
    let value = deployment(&core, &env.limits);
    let host = value.hosts.get(0).expect("worker");
    assert!(!host.awaiting_logins);
    assert_eq!(host.programs.get(0).expect("source").state, Some(LoginState::Usable));
}
#[test]
fn an_accounts_watch_includes_its_holders_host_facts() {
    let (mut core, env) = program_facts();
    program_inventory(&mut core, &env, LoginState::Usable);
    let Document::Accounts(value) =
        make(&core, &env.limits, 1, &Subject::Accounts { party: 1 }, &window(), env.wall).expect("own accounts")
    else {
        panic!("accounts")
    };
    let host = value.program_hosts.get(0).expect("holder's host");
    assert_eq!(host.name.as_ref(), b"alpha");
    assert_eq!(host.programs.get(0).expect("source").state, Some(LoginState::Usable));
}
#[test]
fn an_accounts_watch_excludes_other_holders_programs() {
    let (mut core, env) = program_facts();
    program_inventory(&mut core, &env, LoginState::Usable);
    let Document::Accounts(value) =
        make(&core, &env.limits, 2, &Subject::Accounts { party: 2 }, &window(), env.wall).expect("own accounts")
    else {
        panic!("accounts")
    };
    assert!(value.program_hosts.is_empty());
}
#[test]
fn an_unanswered_inventory_stays_unknown_in_the_document() {
    let (core, env) = program_facts();
    let value = deployment(&core, &env.limits);
    let host = value.hosts.get(0).expect("worker");
    assert!(host.awaiting_logins);
    assert_eq!(host.programs.get(0).expect("source").state, None);
}
#[test]
fn program_diagnostics_report_their_cut() {
    let (mut core, mut env) = program_facts();
    env.limits.documents.text_bytes = 3;
    program_inventory(
        &mut core,
        &env,
        LoginState::Failed { reason: SourceFailure::Exited, detail: b"failure details".as_slice().into() },
    );
    let value = deployment(&core, &env.limits);
    let row = value.hosts.get(0).expect("worker").programs.get(0).expect("source");
    assert!(row.cut);
    assert_eq!(row.state, Some(LoginState::Failed { reason: SourceFailure::Exited, detail: b"fai".as_slice().into() }));
}

#[test]
fn a_host_names_the_person_whose_logins_it_keeps() {
    let (mut core, env) = program_facts();
    program_inventory(&mut core, &env, LoginState::Usable);
    let value = deployment(&core, &env.limits);
    assert_eq!(value.hosts.get(0).expect("worker").rule, HostRule::Person(1));
}

#[test]
fn a_hellos_reason_reaches_the_held_refusal() {
    let (mut core, limits) = source(&[1], 2);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let channel = Token::new(9);
    let expected = Some(fleet::HelloRefused {
        why: fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Window { charter: 1, model: 0 } },
        figures: Some(fleet::Figures { required: 8192, offered: 8191 }),
    });
    let mut bounds = fixtures::bounds();
    bounds.endpoints = Box::new([EndpointBound { endpoint: 1, window: 8191, output: 1024 }]);
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Fleet(fleet::Event::Hello {
            worker: 0,
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds,
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        }),
    );
    let Some(Output::Host(HostWork::Refuse { channel: refused, hello })) = out.pop() else {
        panic!("held hello refusal");
    };
    assert_eq!(refused, channel);
    assert_eq!(hello, expected);
}
