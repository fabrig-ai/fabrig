//! Real init bytes through startup parsing and the root's project/adoption decisions.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary regression code retains whole snapshots and prints its offline measurement"
)]
use super::{application, config, parse};
use crate::{settings, tests::fixtures};
use ::core::str;
use jig_domain_core as core;
use jig_domain_people as people;
use skein_lib::{List, ReplyTo, Secret, Token};
use temper_engine_domain::{self as engine, Delivery, Event, Key, PartyInput, Record};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, forge_stand::ForgeStand, store::Store};

fn generated_files() -> temper_init::Answer {
    temper_init::files(
        &temper_init::Facts { binary: b"/bin/temper", git: Some(b"/bin/git"), claude: None, login: Some(b"ada") },
        &temper_init::Directories { config: b"/config", data: b"/data" },
        &[0; 32],
    )
    .expect("actual init producer")
}

fn generated() -> (engine::Config, engine::Limits) {
    generated_with_test(None)
}
fn generated_with_test(test: Option<&[u8]>) -> (engine::Config, engine::Limits) {
    let mut files = settings::Files { entries: List::with_capacity(8) };
    for file in generated_files().files {
        if let temper_init::Content::Bytes { bytes, .. } = file.content {
            let mut path = match file.directory {
                temper_init::Directory::Config => b"/config/".to_vec(),
                temper_init::Directory::Data => b"/data/".to_vec(),
            };
            path.extend_from_slice(file.name);
            files.entries.push((path.into_boxed_slice(), Secret::new(bytes))).expect("generated files");
        }
    }
    let directories = config::Directories::given(b"/config", b"/data", b"/cache").expect("absolute directories");
    let mut document: serde_json::Value = serde_json::from_slice(&temper_config_shell::init_document(false)).unwrap();
    if let Some(test) = test {
        document["application"]["test"] = serde_json::from_slice(test).unwrap();
    }
    let document = serde_json::to_vec(&document).unwrap();
    let parsed = parse(&document, &directories).expect("real welcome preparation");
    let mut problems = super::Problems::empty();
    let resolved = application::resolve(&parsed.application, &files, &mut problems).expect("generated file values");
    assert!(problems.is_empty());
    let mut settings = settings::Engine {
        build: "",
        schemas: fixtures::link_setup::prepared_schemas(),
        store_limits: None,
        host_reply_bytes: None,
        agent_charter_bytes: None,
        setups: Box::new([]),
        owned_forgejo: None,
        owned_runner: None,
        test_github: parsed.application.test_github,
        directories: directories.clone(),
        jig: parsed.engine,
        clients: parsed.application.clients,
        sign_in: resolved.sign_in,
        push: resolved.push,
        webhooks: resolved.webhooks,
        files,
        demo: parsed.application.demo,
        welcome_without_box: false,
        program_environment: Box::new([]),
        host_part: temper_engine_domain::room::HostPart {
            allowance: u64::MAX,
            ..temper_engine_domain::room::HostPart::EMPTY
        },
        kinds: Box::default(),
        period_span: crate::stock::PERIOD_SPAN,
        kinds_stock: Box::default(),
        landing_held: false,
        limits: parsed.application.limits,
    };
    let limits =
        temper_engine_service::startup::engine_limits(&mut settings.jig.limits, &settings.limits, settings.jig.memory)
            .expect("unchanged effective limits");
    settings.kinds = crate::stock::kinds(&limits, *settings.jig.connectors.first().unwrap());
    let seeds = fixtures::seeds();
    let core = config::core(&settings.jig, seeds.deployment, seeds.seed);
    let (forge, identities) = crate::forge::config(&settings, seeds.deployment);
    let forges = Box::new([]);
    (
        engine::Config {
            charter_bindings: settings::charter_bindings(&settings.jig),
            host_part: temper_engine_domain::room::HostPart {
                allowance: u64::MAX,
                ..temper_engine_domain::room::HostPart::EMPTY
            },
            kinds_stock: crate::stock::forge(&limits),
            machine: Some(crate::system::machine_config(settings.test_github.as_ref())),
            period_span: crate::stock::PERIOD_SPAN,
            core,
            forge,
            identities,
            forges,
            playground: crate::system::playground_config(settings.demo.as_ref(), settings.limits.setup.deadline),
            landing_held: false,
            under_box: false,
        },
        limits,
    )
}

fn sign_in_owner(driver: &mut Driver) {
    driver.send(Event::Party(PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(900)),
        identity: people::Identity {
            key: people::IdentityKey { provider: 1, subject: b"ada@localhost".as_slice().into() },
            login: b"ada".as_slice().into(),
            name: b"Ada".as_slice().into(),
        },
    }));
}

#[test]
fn a_fresh_init_names_the_standard_profiles() {
    let init = temper_config_shell::init_document(false);
    let document: serde_json::Value = serde_json::from_slice(&init).unwrap();
    assert!(document["engine"].get("limits").is_none());
    assert!(document["engine"].get("memory_bytes").is_none());
    assert!(document["application"].get("limits").is_none());
    assert!(document["workers"][0].get("limits").is_none());
    let (_, limits) = generated();
    assert_eq!(limits.tasks.inbox_messages, 82);
    assert_eq!(limits.tasks.message_bytes, 106_462);
    assert_eq!(limits.tasks.result_bytes, 106_462);
    assert_eq!(limits.tasks.inbox_bytes, limits.tasks.inbox_messages * limits.tasks.message_bytes);
}

fn started_owner() -> Driver {
    let (config, limits) = generated();
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    driver.settle();
    sign_in_owner(&mut driver);
    driver.settle();
    driver
}

#[test]
fn a_fresh_engine_refuses_a_name_reserved_by_temper() {
    let mut driver = started_owner();
    for (request, name) in [(1, "Needs"), (2, "Work")] {
        ask(
            &mut driver,
            request,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MakeProject { name: name.into(), policy: 1, maker: None },
            ),
        );
        assert_eq!(
            reply(&driver, request),
            &people::Reply::Outcome(people::Outcome::refused(people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::Name(people::NameRule::Reserved),
            })),
            "{name}"
        );
    }
}

#[test]
fn a_fresh_box_me_lists_the_stock_charters_at_fabrig_scale() {
    const EMPTY: Token = Token::new(901);
    const READ: Token = Token::new(902);
    let mut driver = started_owner();
    driver.send(Event::Party(PartyInput::Read {
        reply_to: ReplyTo::new(EMPTY),
        sign_in: driver.session(),
        read: Box::new(core::reads::Read::Frame),
    }));
    driver.settle();
    let document = driver
        .delivered
        .iter()
        .find_map(|delivery| {
            let Delivery::Read { reply, answer: core::reads::Answer::Document(document) } = delivery else {
                return None;
            };
            (*reply == ReplyTo::new(EMPTY)).then_some(document)
        })
        .expect("owner's initial frame");
    let core::documents::Document::Frame(frame) = document.as_ref() else { panic!("frame") };
    assert!(frame.projects.is_empty());
    ask(
        &mut driver,
        1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Hello".into(), policy: 1, maker: None },
        ),
    );
    assert_eq!(reply(&driver, 1), &people::Reply::Outcome(people::Outcome::ProjectMade { project: 1 }));
    driver.send(Event::Party(PartyInput::Read {
        reply_to: ReplyTo::new(READ),
        sign_in: driver.session(),
        read: Box::new(core::reads::Read::Frame),
    }));
    driver.settle();
    let document = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            let Delivery::Read { reply, answer: core::reads::Answer::Document(document) } = delivery else {
                return None;
            };
            (*reply == ReplyTo::new(READ)).then_some(document)
        })
        .expect("owner's frame");
    let core::documents::Document::Frame(frame) = document.as_ref() else { panic!("frame") };
    let project = frame.projects.iter().find(|project| project.project == 1).expect("first made project");
    let offered = project.creating.as_ref().expect("owner may start a chat");
    let core::acts::Bounds::Create { procedures, charters, .. } = &offered.within else { panic!("create bounds") };
    assert_eq!(
        procedures.iter().map(|procedure| (procedure.connector, procedure.code)).collect::<Vec<_>>(),
        [
            (1, 2),
            (core::RECURRING, core::GATHERING),
            (1, 3),
            (1, 4),
            (1, 6),
            (1, 8),
            (1, forge::FLAKE_TRIALS_CODE),
            (1, forge::WARM_CODE)
        ]
    );
    assert_eq!(charters.as_slice(), STOCK_OFFERS.map(|(number, _, _)| number));
    for (number, turns, seconds) in STOCK_OFFERS {
        let token = Token::new(1000 + u64::from(number));
        driver.send(Event::Party(PartyInput::Read {
            reply_to: ReplyTo::new(token),
            sign_in: driver.session(),
            read: Box::new(core::reads::Read::Setting {
                project: None,
                setting: core::settings::Setting::Charter(number),
                revision: 1,
                proposal: None,
            }),
        }));
        driver.settle();
        let charter = driver
            .delivered
            .iter()
            .find_map(|delivery| {
                let Delivery::Read { reply, answer: core::reads::Answer::Setting(document) } = delivery else {
                    return None;
                };
                if *reply != ReplyTo::new(token) {
                    return None;
                }
                let Some(core::settings::Value::Charter(charter)) = &document.value else { panic!("stock charter") };
                Some(charter)
            })
            .expect("offered charter's current run policy");
        assert_eq!(charter.number, number);
        assert_eq!(charter.policy.turns, turns, "charter {number}");
        assert_eq!(charter.policy.time, skein_lib::Duration::from_secs(seconds), "charter {number}");
        assert_eq!(charter.policy.reserve_turns, 1, "charter {number}");
        let reserve = skein_lib::Duration::from_secs(if number == 9 { 60 } else { 300 });
        assert_eq!(charter.policy.reserve_time, reserve, "charter {number}");
    }
}

// Charter number, maximum turns, and wall seconds, in offer order. Zero leaves the bound to the host.
const STOCK_OFFERS: [(u32, u32, u64); 10] = [
    (2, 800, 28_800),
    (4, 800, 28_800),
    (5, 800, 28_800),
    (9, 4, 300),
    (11, 64, 3600),
    (13, 800, 28_800),
    (14, 800, 28_800),
    (15, 800, 28_800),
    (16, 800, 28_800),
    (17, 0, 0),
];

fn policies(driver: &Driver) -> Vec<(u32, people::PolicyValue)> {
    driver
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(core::Record::People(people::Stored::Policy { project, value, .. })) => {
                Some((*project, value.clone()))
            }
            Record::Core(_) | Record::Forge { .. } => None,
        })
        .collect()
}

fn ask(driver: &mut Driver, key: u8, ask: jig_domain_people::PartyIntent) {
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: driver.session(),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
}

fn reply(driver: &Driver, request: u8) -> &people::Reply {
    driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let Delivery::WebReply { to, reply } = delivery
                && *to == ReplyTo::new(Token::new(u64::from(request)))
            {
                Some(reply)
            } else {
                None
            }
        })
        .expect("one completed people request")
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::disallowed_macros,
    clippy::print_stderr,
    reason = "one offline proof checks selected outcomes and reports its exact snapshot measurement"
)]
fn real_init_policy_fits_with_two_long_github_repositories() {
    let (config, limits) = generated();
    // Init runs the Standard profile; also prove the stricter product question.
    assert_eq!(limits.policy_bytes, 16_384);
    assert!(config.core.seed_projects.is_empty());
    assert_eq!(config.kinds_stock.len(), 16);
    assert!(config.kinds_stock.iter().any(|row| (row.kind, row.scope, row.number) == (24, 0, 1)
        && row.value.value == forge::settings::Value::RunConfinement([].into())
        && row.value.size == 4));
    assert!(config.kinds_stock.iter().all(|row| ![2, 4, 5, 6].contains(&row.kind)));
    assert!(config.kinds_stock.iter().any(|row| (row.kind, row.scope, row.number) == (9, 0, 17)));
    let stock = config.core.defaults.policies.get(&1).expect("stock policy 1");
    let snapshot =
        core::policy_snapshot(&stock.policy, &stock.permissions, &stock.templates).expect("whole stock policy");
    assert_eq!(limits.authority.projects, 8);
    assert!(engine::refused(generated().0, &limits).is_empty());
    let mut strict = limits;
    strict.policy_bytes = 8192;
    assert!(engine::refused(generated().0, &strict).is_empty(), "the landing join also admits at 8192");
    // Chosen GitHub-shaped owner: 39 ASCII bytes; repositories reach the
    // unchanged adoption field bound (64), not GitHub's external name limit.
    // Admission below proves acceptance by the current code, without live API claims.
    let owner = vec![b'o'; 39];
    assert_eq!(limits.forge.name_bytes, 64);
    let first = vec![b'a'; 64];
    let second = vec![b'b'; 64];
    let mut kept = fixtures::forge_record(2);
    kept.kind = forge::Kind::GitHub;
    kept.place.api.host = b"api.github.com".as_slice().into();
    kept.place.api.port = 443;
    kept.place.api.tls = Some(b"api.github.com".as_slice().into());
    kept.place.git = b"https://github.com".as_slice().into();
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    driver.settle();
    driver.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Forge(kept)) }]), Box::new([]));
    driver.reopen(generated().0);
    driver.forge = Some(ForgeStand::with(&[(&owner, &first, 7), (&owner, &second, 8)]).at_forge(2));
    driver.settle();
    let before = policies(&driver);
    assert_eq!(before.len(), 0);
    sign_in_owner(&mut driver);
    driver.send(Event::Forge(Box::new(forge::Event::Connection {
        forge: 2,
        state: forge::Connection::Connected { id: 1, login: b"app[bot]".as_slice().into() },
    })));
    driver.settle();
    assert_eq!(policies(&driver), before, "connection and sign-in make no project policy");
    for (key, name, repository) in [(1, &first, 7), (2, &second, 8)] {
        ask(
            &mut driver,
            key,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MakeProject {
                    // Keep the full repository name for adoption and the project name at jig's bound.
                    name: str::from_utf8(&name[..people::NAME_BYTES]).expect("ASCII project name").into(),
                    policy: 1,
                    maker: None,
                },
            ),
        );
        let project = u32::from(key);
        assert_eq!(reply(&driver, key), &people::Reply::Outcome(people::Outcome::ProjectMade { project }));
        let adoption = forge::Adoption {
            project,
            forge: 2,
            host: b"github.com".as_slice().into(),
            owner: owner.clone().into_boxed_slice(),
            name: name.clone().into_boxed_slice(),
            prefix: b"temper/".as_slice().into(),
            role: forge::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
            home: true,
        };
        // Welcome sends a typed application; its real route locates the
        // repository before producing the generic, core-admitted Adopt.
        driver.send(Event::Party(PartyInput::Application {
            scope: people::ApplicationScope::Project(project),
            reply_to: ReplyTo::new(Token::new(u64::from(key + 10))),
            sign_in: driver.session(),
            key: [key + 10; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(forge::Ask::Adopt(adoption)),
        }));
        driver.settle();
        let adopted = driver
            .delivered
            .iter()
            .find_map(|delivery| {
                if let Delivery::Application { to, outcome } = delivery
                    && *to == ReplyTo::new(Token::new(u64::from(key + 10)))
                {
                    Some(outcome)
                } else {
                    None
                }
            })
            .expect("completed adoption");
        let Some(engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(adopted))) = adopted else {
            panic!("long-name repository adopted: {adopted:?}")
        };
        assert_eq!(adopted.repository, skein_forge::api::Repository { forge: 2, repository });
        let Some(Record::Forge { row }) =
            driver.store.rows.get(&Key::Forge(forge::Key::Repository(adopted.repository)))
        else {
            panic!("committed adopted repository")
        };
        let forge::Stored::Repository(row) = row.as_ref() else { panic!("repository key names its row") };
        assert_eq!((row.project, row.home), (project, true));
        let after = policies(&driver);
        assert_eq!(after.len(), usize::from(key));
        for (_, value) in &after {
            assert_eq!(value, &snapshot, "adoption adds no policy grants, requirements or metadata");
        }
    }
    let capacity = u8::try_from(limits.authority.projects).expect("profile project capacity fits request keys");
    for key in 3..=capacity {
        ask(
            &mut driver,
            key,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MakeProject {
                    name: format!("project-{key}").into(),
                    policy: 1,
                    maker: None,
                },
            ),
        );
        assert_eq!(
            reply(&driver, key),
            &people::Reply::Outcome(people::Outcome::ProjectMade { project: u32::from(key) })
        );
    }
    ask(
        &mut driver,
        capacity + 1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Past-capacity".into(), policy: 1, maker: None },
        ),
    );
    assert_eq!(
        reply(&driver, capacity + 1),
        &people::Reply::Outcome(people::Outcome::refused(people::Refusal::Limit {
            which: people::LimitKind::Projects
        })),
        "the next welcome selection exceeds the profile's project capacity"
    );
    let bytes = people::policy_bytes(&snapshot).expect("exact joined snapshot bytes");
    assert_eq!(bytes, fixtures::STOCK_POLICY_BYTES);
    std::eprintln!(
        "real init joined policy: {bytes}/8192 requested bytes, configured bound {}; profile project capacity {capacity}; adopted=2; owner=39, repositories=64 bytes each; next welcome MakeProject refuses Projects",
        limits.policy_bytes
    );
    assert!(bytes <= 8192);
}

#[test]
fn the_template_machine_gives_the_domain_its_places() {
    let mut world = None;
    for test in [None, Some(br#"{"github":null}"#.as_slice()), Some(br#"{"github":{"api":{"socket":"127.0.0.1:9999"},"transport":"plaintext","remote":"http://127.0.0.1:9999","web":"http://127.0.0.1:9998","git":"bin/github-git"}}"#.as_slice())] {
        let (config, limits) = generated_with_test(test);
        assert!(config.forges.is_empty());
        assert!(config.identities.is_empty());
        let machine = config.machine.as_ref().expect("machine is passed to the domain");
        let fake = test.is_some_and(|test| test != br#"{"github":null}"#);
        if fake {
            assert_eq!(machine.github.api.host.as_ref(), b"127.0.0.1");
            assert_eq!(machine.github.api.port, 9999);
            assert!(machine.github.api.tls.is_none());
            assert_eq!(machine.github.git.as_ref(), b"http://127.0.0.1:9999");
            assert_eq!(machine.github.web.as_deref(), Some(b"http://127.0.0.1:9998".as_slice()));
            assert_eq!(machine.github_git_program.as_deref(), Some(b"/data/bin/github-git".as_slice()));
        } else {
            assert_eq!(machine.github.api.host.as_ref(), b"api.github.com");
            assert_eq!(machine.github.api.port, 443);
            assert_eq!(machine.github.api.tls.as_deref(), Some(b"api.github.com".as_slice()));
            assert_eq!(machine.github.git.as_ref(), b"https://github.com");
            assert_eq!(machine.github.web.as_deref(), Some(b"https://github.com".as_slice()));
            assert!(machine.github_git_program.is_none());
        }
        let place = machine.github.clone();
        let git_program = machine.github_git_program.clone();
        // Absent and null both select the asserted stock machine; exercise that world once.
        if fake || world.is_none() {
            let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
            driver.settle();
            sign_in_owner(&mut driver);
            driver.settle();
            driver.send(Event::Party(PartyInput::Application {
                reply_to: ReplyTo::new(Token::new(903)), sign_in: driver.session(), key: [3; 16], digest: [3; 32],
                scope: people::ApplicationScope::Deployment,
                request: engine::Application::Forge(forge::Ask::Connect {
                    forge: forge::Making::New(forge::ForgeAsk::GitHub), how: forge::How::GitHubManifest { back: None },
                }), carried: None,
            }));
            driver.settle();
            world = Some(driver);
        }
        let driver = world.as_ref().expect("machine world");
        let record = driver.store.rows.values().find_map(|record| {
            if let Record::Forge { row } = record && let forge::Stored::Forge(record) = row.as_ref() {
                Some(record)
            } else { None }
        }).expect("Connect keeps its new GitHub forge");
        assert_eq!(record.place, place);
        assert_eq!(record.git_program, git_program);
    }
}
