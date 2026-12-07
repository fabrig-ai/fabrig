//! Waiting repository revisions through the engine's store and party read ports
//! (temper/docs/design/domain/landing-settings.md, 1.4).
#![cfg(test)]
use engine::{
    Config, Delivery, Domain, Event, ForgeRead, ForgeReadAnswer, Key, KindValue, Limits, PartyInput, PartyRequest,
    Record, Request, RestartAnswer, RestartRow,
};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core::{
    self as core, CoreKey, CoreRecord,
    reads::{Answer, Why},
    settings as core_settings,
};
use jig_domain_people::{ApplicationScope, Holding, Outcome, Reply, Role, Stored};
use skein_lib::{Env, ReplyTo, Time, Token, Wall};
use step_start_fixture::{StartStore, config_with_project_room, limits, settle, signed_in_rows};
use temper_client_protocol_wire::v1::{CEILINGS, Record as WireRecord};
use temper_engine_domain as engine;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_step_kit::project_charters::owned_repository;

temper_engine_step_kit::start_fixture!(temper_engine_domain);

const PROJECT: u32 = 1;
const READ_SIGN_IN: u64 = 10;
const READ_REPLY: ReplyTo = ReplyTo::new(Token::new(93));
const EMPTY: &[u8] = b"format = 1\n";
const PAST_GATE_BOUND: &[u8] = b"[[gates]]\nname = 'alpha'\nworkflow = 'alpha.yml'\nblocking = true\n\n[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = true\n";

fn configuration() -> Config {
    const SETTING_BYTES: u32 = 256;
    let mut config = config_with_project_room(7, 2);
    config.kinds_stock = Box::new([]);
    config.core.kinds = Box::new([4, 5].map(|number| core_settings::Kind {
        number,
        scope: core_settings::KindScope::Project,
        connector: 0,
        value_bytes: SETTING_BYTES,
        per_scope: 1,
        charters: 0,
    }));
    let [first] = config.core.seed_projects.as_ref() else { panic!("the fixture's first project") };
    let mut second = first.clone();
    second.number = PROJECT + 1;
    second.name = "project-2".into();
    config.core.seed_projects = Box::new([first.clone(), second]);
    config.core.owners = Box::new([]);
    config
}

fn open(store: &mut StartStore, env: &Env<Limits>) -> Domain {
    let mut domain = Domain::new(configuration(), &env.limits).expect("engine fits");
    engine::step(&mut domain, env, Event::Restart { pending: false });
    store.run(&mut domain, env, false);
    assert!(domain.ready());
    domain
}

fn start(records: StartStore, repositories: u32) -> (Domain, Env<Limits>) {
    start_as(records, repositories, Some(Role::Owner), Some(Role::Owner))
}

fn start_as(
    records: StartStore,
    repositories: u32,
    deployment_role: Option<Role>,
    project_role: Option<Role>,
) -> (Domain, Env<Limits>) {
    let mut limits = limits();
    limits.authority.projects = 2;
    limits.people.projects = 3;
    limits.forge.repositories = repositories;
    limits.forge.client.repositories = repositories;
    limits.forge.gates = 1;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    // Let the first start keep the project policies and the first settings revision.
    let mut store = StartStore::new();
    drop(open(&mut store, &env));
    let Some(Record::Core(core::Record::Core(CoreRecord::Deployment(header)))) =
        store.rows.get_mut(&Key::Core(core::Key::Core(CoreKey::Deployment)))
    else {
        panic!("the first start kept deployment numbering");
    };
    header.people = 1;
    header.sign_ins = READ_SIGN_IN;
    for row in signed_in_rows(deployment_role, READ_SIGN_IN) {
        store.keep(Record::Core(core::Record::People(row)));
    }
    if let Some(role) = project_role {
        store.keep(Record::Core(core::Record::People(Stored::Roles {
            project: PROJECT,
            holdings: Box::new([Holding { person: 1, role }]),
        })));
    }
    for row in records.rows.into_values() {
        store.keep(row);
    }
    (open(&mut store, &env), env)
}

fn read_restart(domain: &mut Domain, env: &Env<Limits>) -> RestartAnswer {
    let reply = restart_delivery(domain, env, READ_SIGN_IN, ApplicationScope::Deployment);
    let Delivery::ForgeRead { reply: READ_REPLY, answer: ForgeReadAnswer::Restart(answer) } = reply else {
        panic!("the deployment owner's restart read: {reply:?}");
    };
    answer
}

fn restart_delivery(domain: &mut Domain, env: &Env<Limits>, sign_in: u64, scope: ApplicationScope) -> Delivery {
    engine::try_step(
        domain,
        env,
        Event::Party(PartyInput::ForgeRead { reply: READ_REPLY, sign_in, scope, query: ForgeRead::Restart }),
    )
    .unwrap();
    for request in settle(domain, env) {
        if let Request::Party(PartyRequest::Deliver(delivery)) = request {
            return delivery;
        }
    }
    panic!("the restart read must answer")
}

#[test]
fn only_the_deployment_owner_reads_restart() {
    let deployment = ApplicationScope::Deployment;
    let project = ApplicationScope::Project(PROJECT);
    for (deployment_role, project_role, reads) in [
        (
            Some(Role::Owner),
            None,
            &[
                (READ_SIGN_IN, deployment, None),
                (READ_SIGN_IN, project, Some(Why::Unknown)),
                (READ_SIGN_IN + 1, deployment, Some(Why::SignedOut)),
            ][..],
        ),
        (Some(Role::Observer), None, &[(READ_SIGN_IN, deployment, Some(Why::Unknown))]),
        (
            None,
            Some(Role::Owner),
            &[(READ_SIGN_IN, project, Some(Why::Unknown)), (READ_SIGN_IN, deployment, Some(Why::Unknown))],
        ),
    ] {
        let (mut domain, env) = start_as(StartStore::new(), 1, deployment_role, project_role);
        for (sign_in, scope, refusal) in reads {
            let expected = match refusal {
                Some(why) => Delivery::Read { reply: READ_REPLY, answer: Answer::None(*why) },
                None => Delivery::ForgeRead {
                    reply: READ_REPLY,
                    answer: ForgeReadAnswer::Restart(RestartAnswer { rows: Box::new([]), more: 0 }),
                },
            };
            assert_eq!(
                restart_delivery(&mut domain, &env, *sign_in, *scope),
                expected,
                "roles {deployment_role:?}/{project_role:?}, sign-in {sign_in}, scope {scope:?}"
            );
        }
    }
}

fn change_setting(
    domain: &mut Domain,
    env: &Env<Limits>,
    against: u32,
    kind: u32,
    value: settings::Value,
    bytes: Box<[u8]>,
) {
    let key = u8::try_from(kind).expect("fixture kind");
    let token = Token::new(u64::from(key));
    let size = u32::try_from(bytes.len()).expect("setting fits");
    let item = core_settings::Item {
        setting: core_settings::Setting::Application { kind, scope: PROJECT, number: 1 },
        edit: core_settings::Edit::Set(core_settings::Value::Application(bytes)),
    };
    let act = Act::one(
        Actor::Party { reply: ReplyTo::new(token), sign_in: READ_SIGN_IN, key: [key; 16] },
        ApplicationScope::Deployment,
        Op::ChangeSettings { against, digest: [key; 32], projects: Box::new([PROJECT]) },
    );
    let change = core_settings::Change { against, items: Box::new([item]), running: core_settings::Running::Stays };
    let event = PartyInput::Act {
        act: Box::new(act),
        carrying: Some(core::Carrying::Settings(Box::new(change))),
        models: Box::new([]),
        kinds: Box::new([KindValue { kind, scope: PROJECT, number: 1, value: settings::SizedValue { size, value } }]),
    };
    engine::try_step(domain, env, Event::Party(event)).unwrap();
    let requests = settle(domain, env);
    let revision = against.checked_add(1).expect("next settings revision");
    assert!(
        requests.contains(&Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            to: ReplyTo::new(token),
            reply: Reply::Outcome(Outcome::SettingsChanged { revision }),
        }))),
        "kind {kind} change must be kept: {requests:?}"
    );
}

fn adopted(project: u32, number: u32, name: &[u8]) -> forge::Repository {
    let mut repo = owned_repository(1);
    repo.project = project;
    repo.home = false;
    repo.provider.repository = number;
    repo.name = name.into();
    repo
}

fn restore(domain: &mut Domain, env: &Env<Limits>, record: forge::Stored) {
    engine::try_step(domain, env, Event::Forge(Box::new(forge::Event::Restore { record }))).unwrap();
}

fn keep(store: &mut StartStore, row: forge::Stored) {
    store.keep(Record::Forge { row: Box::new(row) });
}

fn revision(repo: &forge::Repository, number: u8, file: Option<&[u8]>) -> forge::Stored {
    forge::Stored::RepositoryRevision(forge::RepositoryRevision {
        repository: repo.provider,
        project: repo.project,
        number: u64::from(number),
        commit: Some([number; 32]),
        files: match file {
            Some(file) => {
                Box::new([forge::DotTemperFile { path: b".temper/ci.toml".as_slice().into(), bytes: file.into() }])
            }
            None => Box::new([]),
        },
        observed: u64::from(number),
        refused: None,
    })
}

fn row(name: &[u8], number: u8) -> RestartRow {
    RestartRow {
        name: name.into(),
        revision: forge::ChecksRevision { number: u64::from(number), commit: [number; 32] },
    }
}

#[test]
fn restart_names_only_the_added_changed_and_removed_files() {
    let mut store = StartStore::new();
    let [changed, added, removed, equal, unread, absent, refused, mut read_only] = [
        (1, b"changed".as_slice()),
        (2, b"added"),
        (3, b"removed"),
        (4, b"equal"),
        (5, b"unread"),
        (6, b"absent"),
        (7, b"refused"),
        (8, b"read-only"),
    ]
    .map(|(number, name)| adopted(PROJECT, number, name));
    for repo in [&changed, &added, &removed, &equal, &unread, &absent, &refused, &read_only] {
        keep(&mut store, forge::Stored::Repository(repo.clone()));
    }
    for repo in [&changed, &removed, &equal, &read_only] {
        keep(&mut store, revision(repo, 1, Some(EMPTY)));
    }
    keep(&mut store, revision(&absent, 1, None));
    keep(&mut store, revision(&refused, 1, Some(PAST_GATE_BOUND)));
    let (mut domain, env) = start(store, 8);
    let landing = settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() };
    let bytes = settings::landing_record(&landing).encode(&CEILINGS).expect("landing setting");
    change_setting(&mut domain, &env, 1, 4, settings::Value::Landing(landing), bytes);
    let gates = settings::ProjectGates {
        repositories: Box::new([forge::RepositoryGates {
            repository: absent.provider,
            gates: Box::new([]),
            tiers: Box::new([]),
        }]),
    };
    let bytes = settings::gates_record(&gates).encode(&CEILINGS).expect("gates setting");
    change_setting(&mut domain, &env, 2, 5, settings::Value::Gates(gates), bytes);
    assert_eq!(read_restart(&mut domain, &env), RestartAnswer { rows: Box::new([]), more: 0 });

    restore(&mut domain, &env, revision(&changed, 2, Some(b"format = 1\n# revised\n")));
    restore(&mut domain, &env, revision(&added, 1, Some(EMPTY)));
    restore(&mut domain, &env, revision(&removed, 2, None));
    restore(&mut domain, &env, revision(&read_only, 2, None));
    read_only.kinds.push = false;
    restore(&mut domain, &env, forge::Stored::Repository(read_only));
    assert_eq!(
        read_restart(&mut domain, &env),
        RestartAnswer {
            rows: Box::new([row(b"org/changed", 2), row(b"org/added", 1), row(b"org/removed", 2)]),
            more: 0
        },
    );

    // A valid replacement isn't the same revision this start refused.
    restore(&mut domain, &env, revision(&refused, 2, Some(EMPTY)));
    assert_eq!(
        read_restart(&mut domain, &env),
        RestartAnswer {
            rows: Box::new([
                row(b"org/changed", 2),
                row(b"org/added", 1),
                row(b"org/removed", 2),
                row(b"org/refused", 2)
            ]),
            more: 0,
        },
    );
}

#[test]
fn restart_keeps_32_in_project_then_repository_order() {
    const COUNT: u32 = 35;
    let (mut domain, env) = start(StartStore::new(), COUNT);
    for number in (1..=COUNT).rev() {
        let project = if number <= 2 { PROJECT + 1 } else { PROJECT };
        let repo = adopted(project, number, skein_lib::Decimal::of(u64::from(number)).as_bytes());
        restore(&mut domain, &env, forge::Stored::Repository(repo.clone()));
        restore(&mut domain, &env, revision(&repo, u8::try_from(number).unwrap(), Some(EMPTY)));
    }
    let answer = read_restart(&mut domain, &env);
    assert_eq!(answer.rows.len(), 32);
    assert_eq!(answer.more, 3);
    for (index, number) in (3_u8..=34).enumerate() {
        let digits = skein_lib::Decimal::of(u64::from(number));
        let name = skein_lib::bytes::concat(&[b"org/", digits.as_bytes()]);
        assert_eq!(answer.rows.get(index), Some(&row(&name, number)), "row {index}");
    }
}
