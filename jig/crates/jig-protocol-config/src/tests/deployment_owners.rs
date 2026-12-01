//! First owners hold the deployment's roles (domain/people/README.md, 3).

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "tests are ordinary Rust (programming-model.md, 10.2)"
)]
use super::{
    domain::{core_config, two_projects},
    fixtures::{ENGINE_SMALL, with},
};
use jig_domain_contract::{Ask, Up, lifecycle};
use jig_domain_core::engine::{self, Engine, Peer, application, party, store};
use jig_domain_core::test_access;
use jig_domain_core::{CoreRecord, Record};
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

const PROJECT: u32 = 1;
const SECOND_PROJECT: u32 = 2;
const OWNER: u64 = 1;
const SECOND_PERSON: u64 = 2;
const ONE_SAVE: usize = 1;

fn saves(engine: &mut Engine, env: &Env<jig_domain_core::Limits>, input: party::In) -> Vec<Record> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, engine::Event::Party(input), &mut out);
    let mut records = Vec::new();
    while let Some(request) = out.pop() {
        if let engine::Request::Write(store::Write::Save(record)) = request {
            records.push(record);
        }
    }
    records
}

fn start(engine: &mut Engine, env: &Env<jig_domain_core::Limits>, stored: &[Record]) -> Vec<Record> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, engine::Event::Store(store::In::Opened { pending: false }), &mut out);
    let mut records = Vec::new();
    let mut opened = false;
    for _ in 0_u16..128 {
        let Some(request) = out.pop() else { break };
        let input = match request {
            engine::Request::AskApplication(_) => panic!("the deployment-owner fixture does not judge acts"),
            engine::Request::Held(Peer::Store(store::Out::Load {
                load,
                range: store::Range::Start { ranges, after },
            })) => {
                assert!(after.is_none(), "fixture pages are complete");
                let items = ranges
                    .iter()
                    .flat_map(|range| {
                        let mut rows = stored.iter().filter(|row| range.admits(&row.key())).collect::<Vec<_>>();
                        rows.sort_by_key(|row| row.key());
                        rows.into_iter().map(|row| store::Item::Record(row.clone()))
                    })
                    .collect();
                engine::Event::Store(store::In::Loaded {
                    load,
                    result: store::Answer::Rows(store::Rows::Start { items, next: None }),
                })
            }
            engine::Request::Held(Peer::Store(store::Out::Switch)) => engine::Event::Store(store::In::Switched),
            engine::Request::Held(Peer::Resume(resume)) => engine::Event::Resume(resume),
            engine::Request::Ask(connector, Ask::Lifecycle(lifecycle::Ask::Restore { .. })) => {
                engine::Event::Connector(
                    connector,
                    Up::Lifecycle(lifecycle::Up::Done { stage: lifecycle::RestartStage::Restored }),
                )
            }
            engine::Request::Write(store::Write::Save(record)) => {
                records.push(record);
                continue;
            }
            engine::Request::Now(Peer::Application(application::Out::Start { phase: None })) => {
                opened = true;
                continue;
            }
            engine::Request::Write(store::Write::Erase(_) | store::Write::Wires)
            | engine::Request::Now(
                Peer::Application(
                    application::Out::Start { phase: Some(_) }
                    | application::Out::Numbered { .. }
                    | application::Out::Workers(_)
                    | application::Out::Providers(_)
                    | application::Out::Catalogue { .. }
                    | application::Out::FundingPolicy { .. }
                    | application::Out::SoleOwner { .. }
                    | application::Out::FundingPeriod { .. }
                    | application::Out::SettingsRestored { .. }
                    | application::Out::SettingsBrought(_),
                )
                | Peer::Account(jig_domain_accounts::Request::Signing(jig_domain_accounts::Signing::Restored)),
            )
            | engine::Request::Ask(_, Ask::Lifecycle(lifecycle::Ask::CatchUp)) => {
                continue;
            }
            other @ (engine::Request::Write(_)
            | engine::Request::Ask(..)
            | engine::Request::AskDecided(..)
            | engine::Request::Held(_)
            | engine::Request::Now(_)) => {
                panic!("unexpected first-owner start output: {other:?}")
            }
        };
        engine::step(engine, env, input, &mut out);
    }
    assert!(opened && out.is_empty(), "first-owner start opens and drains its outputs");
    records
}

struct Row {
    shows: &'static str,
    document: Box<[u8]>,
    restart: bool,
    sign_in: bool,
    roles: Vec<(u64, u32, Option<people::Role>)>,
    deployment_saves: usize,
    deployment_policy: usize,
    deployment_owners: &'static [u64],
}

fn rows() -> [Row; 6] {
    let second_owner = with(
        ENGINE_SMALL,
        br#""subject": "owner-a"}"#,
        br#""subject": "owner-a"}, {"provider": 1, "subject": "aaa-owner"}"#,
    );
    [
        Row {
            shows: "one first owner owns the deployment and its configured project",
            document: ENGINE_SMALL.into(),
            restart: false,
            sign_in: false,
            roles: vec![
                (OWNER, people::DEPLOYMENT, Some(people::Role::Owner)),
                (OWNER, PROJECT, Some(people::Role::Owner)),
            ],
            deployment_saves: ONE_SAVE,
            deployment_policy: 0,
            deployment_owners: &[OWNER],
        },
        Row {
            shows: "Small holds two configured projects and the deployment's roles",
            document: two_projects(b'2'),
            restart: false,
            sign_in: false,
            roles: vec![
                (OWNER, people::DEPLOYMENT, Some(people::Role::Owner)),
                (OWNER, PROJECT, Some(people::Role::Owner)),
                (OWNER, SECOND_PROJECT, Some(people::Role::Owner)),
            ],
            deployment_saves: ONE_SAVE,
            deployment_policy: 0,
            deployment_owners: &[OWNER],
        },
        Row {
            shows: "two first owners own the deployment in configuration order",
            document: second_owner,
            restart: false,
            sign_in: false,
            roles: vec![
                (OWNER, people::DEPLOYMENT, Some(people::Role::Owner)),
                (SECOND_PERSON, people::DEPLOYMENT, Some(people::Role::Owner)),
            ],
            deployment_saves: ONE_SAVE,
            deployment_policy: 0,
            deployment_owners: &[OWNER, SECOND_PERSON],
        },
        Row {
            shows: "without projects the first owner still owns the deployment",
            document: super::fixtures::without_projects(ENGINE_SMALL),
            restart: false,
            sign_in: false,
            roles: vec![(OWNER, people::DEPLOYMENT, Some(people::Role::Owner))],
            deployment_saves: ONE_SAVE,
            deployment_policy: 0,
            deployment_owners: &[OWNER],
        },
        Row {
            shows: "a later sign-in gives no deployment role to a non-owner",
            document: ENGINE_SMALL.into(),
            restart: false,
            sign_in: true,
            roles: vec![(SECOND_PERSON, people::DEPLOYMENT, None)],
            deployment_saves: ONE_SAVE,
            deployment_policy: 0,
            deployment_owners: &[OWNER],
        },
        Row {
            shows: "restart restores the first owner's deployment role without reseeding",
            document: ENGINE_SMALL.into(),
            restart: true,
            sign_in: false,
            roles: vec![(OWNER, people::DEPLOYMENT, Some(people::Role::Owner))],
            deployment_saves: 0,
            deployment_policy: 0,
            deployment_owners: &[],
        },
    ]
}

#[test]
fn first_owners_hold_the_deployments_roles_across_start_and_restart() {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: crate::stock().core };
    let mut first_saves = Vec::new();
    for row in rows() {
        let config = core_config(&row.document);
        let declarations: Box<[_]> = config
            .connectors
            .iter()
            .copied()
            .map(jig_domain_contract::Connector)
            .map(jig_domain_contract::Declaration::empty)
            .collect();
        let mut engine = Engine::new(config, &declarations, &env.limits).expect("real Small engine");
        let mut records = start(&mut engine, &env, if row.restart { &first_saves } else { &[] });
        if first_saves.is_empty() {
            first_saves.clone_from(&records);
            first_saves.insert(
                0,
                Record::Core(CoreRecord::Deployment(test_access::core_mut(&mut engine).counters.next_commit())),
            );
        }

        if row.sign_in {
            records.extend(saves(
                &mut engine,
                &env,
                party::In::SignIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(Token::new(1)),
                    identity: people::Identity {
                        key: people::IdentityKey { provider: 1, subject: Box::from(&b"later-person"[..]) },
                        login: Box::new([]),
                        name: Box::new([]),
                    },
                },
            ));
            assert_eq!(
                test_access::core(&engine).people.identity(SECOND_PERSON).unwrap().key.subject.as_ref(),
                b"later-person",
                "{}",
                row.shows
            );
        }
        for &(person, project, expected) in &row.roles {
            assert_eq!(
                test_access::core(&engine).people.role(person, project),
                expected,
                "{}: person {person}, project {project}",
                row.shows
            );
        }
        let rosters: Vec<_> = records
            .iter()
            .filter_map(|record| match record {
                Record::People(people::Stored::Roles { project, holdings }) if *project == people::DEPLOYMENT => {
                    Some(holdings.as_ref())
                }
                Record::Core(_) | Record::People(_) | Record::Tasks(_) | Record::Accounts(_) | Record::Notes(_) => None,
            })
            .collect();
        assert_eq!(rosters.len(), row.deployment_saves, "{}", row.shows);
        let holdings: Vec<_> = rosters.iter().flat_map(|holdings| holdings.iter().copied()).collect();
        let expected: Vec<_> =
            row.deployment_owners.iter().map(|&person| people::Holding { person, role: people::Role::Owner }).collect();
        assert_eq!(holdings, expected, "{}", row.shows);
        let mut policies = 0;
        for record in &records {
            if let Record::People(people::Stored::Policy { project, .. }) = record
                && *project == people::DEPLOYMENT
            {
                policies += 1;
            }
        }
        assert_eq!(policies, row.deployment_policy, "{}", row.shows);
    }
}
