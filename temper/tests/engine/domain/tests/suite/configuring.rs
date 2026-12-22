//! Scripted Ask temper and settings-family chats through the root and jig's store.
mod asking_forge;
pub(crate) mod asking_person;
mod asking_proposal;
mod confinement;
#[path = "drafter_notes.rs"]
mod drafter_notes;
mod ended_goals;
mod fixture;
mod remembering;
use fixture::*;
use jig_domain_core::{self as core, settings as s};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Event, PartyInput};
use temper_engine_domain_world::host_tool::host_tool;
use temper_engine_domain_world::observed_run::ObservedRun;

// People in this story: owner (forge 7), signed-in member (8), retained
// writer (1), another project's person (9), adopted collaborator (2), service.
// The other initial owner takes number 2; account setup takes number 3.
const OWNER_PERSON: u64 = 1;

fn project_people_setup(mode: temper_engine_domain_forge::Mode, _login: &[u8]) -> (engine::Config, engine::Limits) {
    use temper_engine_domain_forge as forge;
    let mut config = member_config();
    let other = core::SeedProject {
        number: 2,
        name: "Other-project".into(),
        policy: config.core.seed_projects[0].policy.clone(),
    };
    config.core.seed_projects = config.core.seed_projects.into_vec().into_iter().chain([other]).collect();
    let mut owners = config.core.owners.into_vec();
    owners.push(people::InitialOwner { project: 2, identity: temper_engine_domain_forge::user_key(1, 9_u64) });
    config.core.owners = owners.into();
    config.forges[0].mode = mode;
    let place = forge::Place {
        api: forge::Address { host: b"forge.example".as_slice().into(), port: 3847, tls: None },
        git: b"http://forge.example:3847".as_slice().into(),
        web: None,
    };
    config.machine = Some(forge::Machine { github: place, github_git_program: None });
    let mut bounds = limits();
    bounds.people.people = 6; // Five people and the deployment service.
    bounds.people.sign_ins = 4; // Owner, member, writer and other project's owner.
    bounds.people.identity_bytes = 128; // Logins and the private display name fit.
    bounds.people.projects = 3; // Two projects and the deployment.
    bounds.people.initial_owners = 3;
    bounds.people.holdings = 8; // Five project parties and two other owner holdings.
    bounds.authority.projects = 2;
    (config, bounds)
}

fn box_approval_world(second_owner: bool) -> World {
    use skein_fake_forge_domain::api::Permission;
    let mut world = box_approval_fixture(second_owner);
    let mut forge = temper_engine_domain_world::forge_stand::ForgeStand::with(&[(b"org", b"repo", 2)]);
    for user in [2, 7] {
        forge.grant(b"org/repo", user, Permission::None);
    }
    world.driver.forge = Some(forge);
    adopt_repository_home(&mut world, PROJECT, b"repo", 28, temper_engine_domain_forge::Role::Owned, true);
    world
}

pub(super) fn hex_segment(segment: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(segment.len() * 2);
    for byte in segment {
        write!(hex, "{byte:02x}").expect("writing a hex address to a string");
    }
    hex
}

fn approval_items(
    world: &mut World,
    run: &engine::Assignment,
    completion: u32,
    role: u32,
    people: u32,
) -> serde_json::Value {
    use serde_json::json;
    let setting = json!({"kind":"landing-rule","number":1});
    let (text, _) = see_whole(&mut world.driver, run, completion, "settings landing-rule 1 project");
    let (_, text) = text.split_once('\n').expect("landing rule heading");
    let mut landing = serde_json::Deserializer::from_str(text)
        .into_iter::<serde_json::Value>()
        .next()
        .expect("rule before application status")
        .expect("landing rule JSON");
    let home = world
        .driver
        .root
        .forge()
        .repository(skein_forge::api::Repository { forge: 1, repository: 2 })
        .expect("adopted repository for the approval");
    let segments = [b"forge".as_slice(), home.host.as_ref(), home.owner.as_ref(), home.name.as_ref(), b"branch"];
    landing["pattern"]["segments"] = json!(segments.map(hex_segment));
    landing["approvals"] = json!([{"role":role,"people":people,"freshness":"exact"}]);
    json!([{"setting":setting,"set":landing}])
}

fn refuse_owner_approval(
    world: &mut World,
    run: &engine::Assignment,
    completion: u32,
    against: u32,
    items: &serde_json::Value,
    counts: (u32, u32),
) {
    let before = world.settings_rows();
    let (text, error) = parts_call(world, run, completion, against, items, false);
    assert!(error, "{text}");
    let (required, eligible) = counts;
    assert!(text.starts_with("propose_settings: not proposed, as acceptance would refuse it: "), "{text}");
    assert!(text.contains(&format!(
        "project 1 role 0 on forge forge.example:3847 requires {required} distinct known forge people; currently {eligible} eligible"
    )), "{text}");
    assert_eq!(world.settings_rows(), before, "a refused proposal changes no settings");
}

fn approval_context(world: &mut World, run: &engine::Assignment, requester: &str) {
    let (inventory, _) = see_whole(&mut world.driver, run, 1, "settings");
    assert_eq!(inventory.lines().find(|line| line.starts_with("  person 1 person:")), Some(requester), "{inventory}");
    assert!(
        inventory.contains(
            "forge forge.example:3847 configured owned-forge account ada; project membership unverified by this row"
        ),
        "{inventory}"
    );
    approval_documentation(world, run);
    let words = std::str::from_utf8(&run.run.policy.instructions).expect("stock instructions");
    for rule in [
        "use their own role: owner (0)",
        "Read inventory",
        "needs nothing added",
        "is not a person",
        "the project asks for approval, not the person",
        "the project policy's permission mapping first; use only a verified role",
        "maintainer (1), never owner (0)",
        "don't promise that an admin can make role 0 work",
        "After re-adoption, reread inventory and start the request afresh",
    ] {
        assert!(words.contains(rule), "missing stock rule: {rule}");
    }
}

fn approval_documentation(world: &mut World, run: &engine::Assignment) {
    let (documentation, _) = see_whole(&mut world.driver, run, 20, "help landing-rule");
    assert!(documentation.contains("Stock maps admin to maintainer (1)"), "{documentation}");
}

#[test]
fn a_box_person_known_by_the_forges_link_approves_with_nothing_added() {
    use temper_engine_domain_forge as forge;
    const LINKED_REQUESTER: &str = "  person 1 person: role 0, requester, forge forge.example:3847 user 7";
    const UNKNOWN_REQUESTER: &str =
        "  person 1 person: role 0, requester, forge identity unknown: cannot count for approvals";
    for (name, link, second_owner, requester, eligible) in [
        ("owned Forgejo linked", Some(7), false, LINKED_REQUESTER, 1),
        ("two deployment owners after restart", Some(7), true, UNKNOWN_REQUESTER, 0),
        ("no link, then admin adoption", None, false, UNKNOWN_REQUESTER, 0),
    ] {
        eprintln!("box approval world: {name}");
        let mut world = box_approval_world(second_owner);
        if let Some(user) = link {
            world.driver.send(Event::Forge(Box::new(forge::Event::PersonOf {
                forge: 1,
                answer: forge::PersonAnswer::Is(user),
            })));
            world.driver.settle();
        }
        if second_owner {
            restart_box_with_second_owner(&mut world);
        }
        let run =
            world.chat_words(ASK_TEMPLATE, world.owner, 20, b"Keep CI and agent review. Ask who else should approve.");
        world.ask(
            world.owner,
            21,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Message {
                    task: run.task,
                    words: b"A person too, please: me for now.".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            ),
        );
        let run = world.next(&run);
        heard_approval_turn(&mut world, &run, b"A person too, please: me for now.");
        approval_context(&mut world, &run, requester);
        let items = approval_items(&mut world, &run, 40, 0, 1);
        if eligible == 1 {
            let proposal = propose(&mut world.driver, &run, 41, 1, &items);
            world.decide(&run, proposal, 22, people::ProposalDecision::Accept, people::Running::Stays);
            assert_eq!(world.head().number, 2, "a linked owner needs nothing added on the forge");
            let items = approval_items(&mut world, &run, 50, 0, 2);
            refuse_owner_approval(&mut world, &run, 51, 2, &items, (2, 1));
        } else {
            refuse_owner_approval(&mut world, &run, 41, 1, &items, (1, 0));
            world.ask(
                world.owner,
                23,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::Message {
                        task: run.task,
                        words: b"The proposal was refused: role 0 has 0 eligible people.".as_slice().into(),
                        kind: jig_domain_contract::ops::MessageKind::Words,
                    },
                ),
            );
            if !second_owner {
                adopted_approval(&mut world, &run);
            }
        }
    }
}

fn heard_approval_turn(world: &mut World, run: &ObservedRun, expected: &[u8]) {
    assert_heard(run, expected);
    let read = run.messages.iter().map(|word| word.number).max();
    let turn = world.driver.task(run.task).expect("live configuring chat").turn() + 1;
    world.driver.send(temper_engine_domain_world::protocol::turn(
        CHANNEL,
        run.task,
        run.attempt,
        turn,
        0,
        read,
        b"Read the person's reply",
    ));
    world.driver.settle();
}

fn adopted_approval(world: &mut World, run: &engine::Assignment) {
    world.driver.forge.as_mut().expect("fake forge").grant(
        b"org/repo",
        2,
        skein_fake_forge_domain::api::Permission::Admin,
    );
    adopt_repository(world, PROJECT, b"repo", 29);
    world.ask(
        world.owner,
        24,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Message {
                task: run.task,
                words: b"Done: I am a collaborator on the forge with admin permission and adopted again."
                    .as_slice()
                    .into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let run = world.next(run);
    heard_approval_turn(
        world,
        &run,
        b"Done: I am a collaborator on the forge with admin permission and adopted again.",
    );
    let (inventory, _) = see_whole(&mut world.driver, &run, 50, "settings");
    assert!(inventory.contains("person 1 person: role 0, requester, forge identity unknown"), "{inventory}");
    assert!(inventory.contains("person 3: role 1, forge forge.example:3847 user 2"), "{inventory}");
    let items = approval_items(world, &run, 51, 0, 1);
    refuse_owner_approval(world, &run, 52, 1, &items, (1, 0));
    let items = approval_items(world, &run, 60, 1, 1);
    let proposal = propose(&mut world.driver, &run, 61, 1, &items);
    world.decide(&run, proposal, 27, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2, "fresh maintainer proposal accepted");
}

#[test]
fn a_members_proposal_waits_for_an_owner() {
    let mut world = World::new(member_config());
    let member = world.member();
    let run = world.chat(ASK_TEMPLATE, member, 20);
    let value = see_charter(&mut world.driver, &run, 1, CHAT);
    let items = charter_item(value, b"Push early and report the result.");
    let proposal = propose(&mut world.driver, &run, 2, 1, &items);
    assert_eq!(world.head().number, 1);
    let review = world.review(&run, proposal);
    assert_eq!(
        review.waiting.holder,
        tasks::ProposalHolder::Policy { project: people::DEPLOYMENT, kind: tasks::ProposalKind::Settings }
    );
    world.driver.send(Event::Party(PartyInput::Read {
        reply_to: ReplyTo::new(Token::new(91)),
        sign_in: world.owner,
        read: Box::new(core::reads::Read::Inbox {
            group: core::reads::Group::Proposals,
            filter: core::reads::Filter { project: None, goal: None },
            from: None,
        }),
    }));
    world.driver.settle();
    let inbox = world
        .driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::Read { answer: core::reads::Answer::Page(page), .. } = delivery {
                Some(page)
            } else {
                None
            }
        })
        .expect("owner's proposal inbox");
    assert!(inbox.rows.iter().any(|row| matches!(row,
        core::reads::PageRow::Inbox(entry) if entry.object == core::documents::InboxObject::Proposal {
            proposer: people::Proposer::Task(run.task), number: proposal
        }
    )));
    world.ask(
        member,
        21,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(run.task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: Some(people::Running::Stays),
            },
        ),
    );
    assert!(matches!(world.reply(21), people::Reply::Outcome(people::Outcome::Refused(_))));
    assert_eq!(world.head().number, 1, "a project role cannot accept the deployment's settings");
    assert_eq!(world.review(&run, proposal).waiting, review.waiting);
    world.decide(&run, proposal, 22, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2);
    assert_heard(&world.next(&run), b"accepted: revision 2 made");
}

#[test]
fn an_accepted_proposal_moves_running_work() {
    let mut world = World::new(moving_config());
    let chat = world.chat(CHAT_TEMPLATE, world.owner, 20);
    let removed = world.chat(REMOVED, world.owner, 21);
    world.park(&chat);
    world.park(&removed);
    let run = world.chat(ASK_TEMPLATE, world.owner, 22);
    let value = see_charter(&mut world.driver, &run, 1, CHAT);
    let mut items = charter_item(value, b"Push each complete change.");
    let mut rules = see_value(&mut world.driver, &run, 10, "settings rules");
    omit_removable(&mut rules["ceiling"]);
    let mut policy = see_value(&mut world.driver, &run, 30, "settings policy 1");
    omit_removable(&mut policy["ceiling"]);
    for role in policy["roles"].as_array_mut().expect("policy roles") {
        omit_removable(&mut role["authority"]);
    }
    // Removing a charter also removes its references, in the same proposal.
    items.as_array_mut().expect("items").extend([
        serde_json::json!({"setting":{"kind":"charter","number":REMOVED},"edit":"removed"}),
        serde_json::json!({"setting":{"kind":"template","number":REMOVED},"edit":"removed"}),
        serde_json::json!({"setting":{"kind":"rules"},"set":rules}),
        serde_json::json!({"setting":{"kind":"policy","number":1},"set":policy}),
        serde_json::json!({"setting":{"kind":"project-policy","project":PROJECT},"set":policy}),
    ]);
    let proposal = propose(&mut world.driver, &run, 50, 1, &items);
    world.decide(&run, proposal, 23, people::ProposalDecision::Accept, people::Running::Moves);
    assert_eq!(world.head().number, 2);
    assert!(world.head().moved);
    assert_eq!(
        world.driver.task(chat.task).expect("stock chat").settings,
        tasks::SettingsRevision { task: 2, run: None }
    );
    assert_eq!(
        world.driver.task(removed.task).expect("removed charter's task").settings,
        tasks::SettingsRevision { task: 1, run: None }
    );
    assert_eq!(
        world.driver.task(run.task).expect("configuring task").settings,
        tasks::SettingsRevision { task: 2, run: Some(1) },
        "the live run keeps its prepared revision"
    );
    let next = world.wake(&chat, 24);
    assert_eq!(next.run.revision, 2);
    assert_eq!(next.run.policy.instructions.as_ref(), b"Push each complete change.");
    let stayed = world.wake(&removed, 25);
    assert_eq!(stayed.run.revision, 1);
    assert_eq!(stayed.run.policy.instructions, removed.run.policy.instructions);
}

// The home file supplies project rule 1, independently of the deployment's
// held settings revision.
fn landing_rule_projects() -> (World, u32) {
    let mut world = World::stock();
    world.ask(
        world.owner,
        19,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Other-project".into(), policy: 1, maker: None },
        ),
    );
    let people::Reply::Outcome(people::Outcome::ProjectMade { project: other }) = *world.reply(19) else {
        panic!("second project made: {:?}", world.reply(19))
    };
    assert_ne!(other, PROJECT);
    world.driver.adopt_way_home(
        23,
        &[
            (b".temper/ways.toml", b"offer = ['land']\n"),
            (b".temper/ways/land.toml", temper_protocol_temper_dir::STOCK_LAND.text),
        ],
        &[],
    );
    (world, other)
}

fn assert_stock_rules(world: &World, project: u32) {
    let rules = world.driver.root.forge().landing_rules(project);
    assert_eq!(rules.as_ref(), temper_engine_domain_forge::settings::Held::stock_project(project));
}

fn read_home_rule(world: &mut World, run: &engine::Assignment, completion: u32) -> (String, serde_json::Value) {
    let (text, _) = see_whole(&mut world.driver, run, completion, "settings landing-rule 1 project");
    let mut lines = text.lines();
    let heading = lines.next().expect("landing rule heading").to_owned();
    let value = serde_json::from_str(lines.next().expect("landing rule value")).expect("rule JSON");
    (heading, value)
}

fn home_rule(up_to_date: bool) -> serde_json::Value {
    serde_json::json!({
        "pattern":{"segments":["6272616e6368"],"last":{"open":""}},
        "enforce":true,"ci":true,"up_to_date":up_to_date,"pull_request":true,
        "gates":[],"approvals":[]
    })
}

fn land_rule_file(world: &mut World, file: &[u8]) -> String {
    use skein_forge::api;
    let path = temper_protocol_temper_dir::LANDING_TOML;
    let driver = &mut world.driver;
    driver.connect_forges();
    driver.send(Event::Credential { number: 1, generation: 1, valid: skein_lib::Duration::from_secs(3600) });
    driver.settle();
    let tip = driver.forge.as_mut().expect("adopted home").advance_file(2, b"main", path, file);
    driver.send(Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint {
        hint: api::Hint {
            repository: api::Repository { forge: 1, repository: 2 },
            change: api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    driver.settle();
    for _ in 0..200 {
        if driver.root.project_temper_revision(PROJECT).is_some_and(|row| row.commit == Some(tip)) {
            break;
        }
        let at = driver.env.now.saturating_add(driver.env.limits.forge.client.hinted);
        driver.fire_at(skein_lib::Duration::from_nanos(at.as_nanos()));
        driver.settle();
    }
    let row = driver.root.project_temper_revision(PROJECT).expect("retained home");
    assert_eq!((row.commit, row.landing_file(), &row.refused), (Some(tip), Some(file), &None));
    let hex = engine::commit_text(&tip);
    format!(
        "landing-rule 1 --project {PROJECT}, from .temper/landing.toml at {}",
        std::str::from_utf8(&hex[..12]).expect("hex commit")
    )
}

const HOME_RULE: &[u8] =
    b"[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\nenforce = true\nci = true\n";

#[test]
fn a_projects_changed_rule_and_charter_are_read_after_a_restart() {
    use serde_json::json;
    use temper_engine_domain_forge::settings::Value;
    use temper_engine_domain_world::kinds::item;

    let (mut world, other) = landing_rule_projects();
    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    assert_stock_rules(&world, other);
    let rule = home_rule(true);
    let heading = land_rule_file(&mut world, &[HOME_RULE, b"up_to_date = true\n"].concat());
    // The producer defaults to 2. First replace stock, then check the final edit
    // is a change rather than falling back to stock.
    world.change(1, 21, Box::new([item(3, 0, 1, &Value::Charter(CHAT))]));
    world.change(2, 22, Box::new([item(3, 0, 1, &Value::Charter(2))]));
    for (restarted, completion) in [(false, 20), (true, 50)] {
        if restarted {
            restart_stock_world(&mut world, &run);
        }
        assert_eq!(world.head().number, 3);
        assert_eq!(read_home_rule(&mut world, &run, completion), (heading.clone(), rule.clone()));
        let (text, _) = settings_whole(
            &mut world.driver,
            &run,
            completion + 10,
            json!({"setting":{"kind":"forge-charter","number":1}}),
        );
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("forge-charter 1, revision 3"));
        assert_eq!(lines.next(), Some("2"));
        assert!(lines.any(|line| line.contains("changed at revision 3")), "{text}");
        assert_stock_rules(&world, other);
    }
}

#[test]
fn a_stock_chat_create_from_the_client_keeps_its_complete_offer() {
    use super::root_routes::open_chat::{client_me_with_models, client_request_with_models};
    use jig_client::{contract as c, shapes};
    let bounds = temper_engine_domain_world::forge_routes::box_limits();
    let mut configuration = config();
    configuration.core.settings =
        temper_engine_service_vocabulary::startup::core(super::stock::engine(), [31; 16], SEED).settings;
    let workers = configuration.core.defaults.workers.clone();
    configuration.core.defaults = super::stock::defaults(bounds.tasks.result_bytes);
    configuration.core.defaults.workers = workers;
    configuration.core.kinds = temper_engine_service_stock::stock::kinds(&bounds, 1);
    configuration.kinds_stock = temper_engine_service_stock::stock::forge(&bounds);
    configuration.core.seed_projects[0].policy =
        configuration.core.defaults.policies.get(&1).expect("stock policy").clone();
    let models = jig_protocol_engine_clients::translate::llm::catalogue(&configuration.core.defaults.models);
    configuration.core.seed_projects = Box::new([]);
    configuration.core.owners =
        configuration.core.owners.into_iter().filter(|owner| owner.project == people::DEPLOYMENT).collect();
    let mut world = World::with_limits(configuration, &bounds);
    world.ask(
        world.owner,
        30,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Hello".into(), policy: 1, maker: None },
        ),
    );
    assert!(
        matches!(world.reply(30), people::Reply::Outcome(people::Outcome::ProjectMade { .. })),
        "project made: {:?}",
        world.reply(30)
    );
    configuring_repository_text(&mut world, &["rules\n".into(), "words\n".into()]);
    adopt_repository_home(&mut world, PROJECT, b"repo", 31, temper_engine_domain_forge::Role::Owned, true);
    let me = client_me_with_models(&mut world.driver, temper_client_tools::limits::client().client.domain, &models);
    let ask = shapes::chat(
        &me,
        PROJECT,
        c::Text::new(b"Add a CSV export to the report".as_slice().into(), me.words_bytes).expect("opening words"),
    )
    .expect("offered stock chat");
    let (ask, models) = client_request_with_models(&ask, models);
    world.driver.send(Event::Party(PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(20)),
                    sign_in: world.owner,
                    key: [20; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models,
        kinds: Box::new([]),
    }));
    world.driver.pump();
    assert!(
        matches!(world.reply(20), people::Reply::Outcome(people::Outcome::Created { .. })),
        "the first stock chat must be created, exact nested answer: {:?}",
        world.reply(20)
    );
}

#[test]
fn settings_and_named_documents_use_the_host_answer_allowance() {
    use serde_json::json;
    let mut world = World::new(settings_config());
    let run = world.chat(SETTINGS_TEMPLATE, world.owner, 20);
    let (inventory, error) = host_tool(&mut world.driver, &run, 1, b"settings", br"{}");
    assert!(!error);
    assert!(inventory.starts_with(b"newest revision 1\n"));
    let policy =
        settings_value(&mut world.driver, &run, 100, json!({"setting":{"kind":"project-policy","project":PROJECT}}));
    assert!(
        policy["permissions"]
            .as_array()
            .expect("permission mapping")
            .iter()
            .any(|row| row == &json!({"connector":1,"permission":3,"role":1})),
        "{policy}"
    );
    let kind = json!({"setting":{"kind":"landing-rule","number":1},"revision":1});
    let (body, error) = host_tool(&mut world.driver, &run, 102, b"settings", kind.to_string().as_bytes());
    assert!(error);
    assert!(std::str::from_utf8(&body).unwrap().starts_with("not read: no such setting at that revision."), "{body:?}");
    let input = json!({"setting":{"kind":"policy","number":1}});
    let (whole, pages) = settings_whole(&mut world.driver, &run, 2, input.clone());
    assert!(whole.len() > 7000, "stock policy exercises a long JSON value");
    assert_eq!(pages, 1, "the configured host allowance holds the whole stock policy");
    let held = settings_charter(&mut world.driver, &run, 110, CHAT);
    world.change(1, 21, Box::new([owner_charter(b"The newest chat instructions.")]));
    let older =
        settings_value(&mut world.driver, &run, 120, json!({"setting":{"kind":"charter","number":CHAT},"revision":1}));
    assert_eq!(older, held, "a live run holds its older charter revision");
    let mut small = limits();
    small.call_answer_bytes = 2048;
    small.authority.segments = 8;
    small.people.people = 4;
    small.people.holdings = 4;
    small.forge.client.answer_bytes = 65_536;
    small.journal.transcript_bytes = 65_536;
    let mut world = World::with_limits(settings_config(), &small);
    configuring_repository(&mut world);
    let run = world.chat(SETTINGS_TEMPLATE, world.owner, 20);
    let (first, error) = host_tool(&mut world.driver, &run, 9, b"settings", input.to_string().as_bytes());
    assert!(!error);
    assert!(first.len() > 1000, "a long value fills the page after its heading");
    let (continued, pages) = settings_whole(&mut world.driver, &run, 10, input);
    assert!(pages > 1);
    assert_eq!(continued, whole, "continuations reconstruct every original byte");
    configuring_documents(&mut world, &run);
}

fn configuring_repository(world: &mut World) {
    configuring_repository_text(world, &["rules\n".repeat(5334), "words\n".repeat(2167)]);
}

fn configuring_repository_text(world: &mut World, contents: &[String; 2]) {
    use skein_fake_forge_domain::api as raw;
    use temper_engine_domain_world::forge_stand::ForgeStand;
    let paths = ["docs/direction.md", "docs/conventions.md"];
    world.driver.forge = Some(ForgeStand::with_setup(
        [(2, "org/repo"), (3, "org/other")]
            .map(|(id, name)| raw::Setup {
                workflows: Box::new([]),
                id,
                name: name.as_bytes().into(),
                default: b"main".as_slice().into(),
                tree: paths
                    .iter()
                    .zip(contents)
                    .map(|(path, content)| raw::File {
                        path: path.as_bytes().into(),
                        content: content.as_bytes().into(),
                    })
                    .collect(),
                labels: Box::new([]),
                protection: None,
                hooked: false,
                checks: raw::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: Box::new([]),
                    latency_min: skein_lib::Duration::ZERO,
                    latency_max: skein_lib::Duration::ZERO,
                    silent: 0,
                    passes: 1000,
                    reruns: 0,
                    cue: None,
                },
            })
            .into(),
    ));
    adopt_repository(world, PROJECT, b"repo", 29);
}

fn configuring_documents(world: &mut World, run: &engine::Assignment) {
    use serde_json::json;
    let paths = ["docs/direction.md", "docs/conventions.md"];
    let contents = ["rules\n".repeat(5334), "words\n".repeat(2167)];
    let (branch, error) = host_tool(&mut world.driver, run, 30, b"read_forge", br#"{"what":"branch","branch":"main"}"#);
    assert!(!error, "{}", String::from_utf8_lossy(&branch));
    let head = std::str::from_utf8(&branch).expect("head").trim();
    for (index, path) in paths.iter().enumerate() {
        for (offset, max_bytes) in [(0, None), (1, Some(64))] {
            let mut input = json!({"what":"file","commit":head,"path":path});
            if let Some(max_bytes) = max_bytes {
                input["max_bytes"] = json!(max_bytes);
            }
            let (body, error) = host_tool(
                &mut world.driver,
                run,
                31 + u32::try_from(index).expect("document index") * 2 + offset,
                b"read_forge",
                input.to_string().as_bytes(),
            );
            assert!(!error, "{}", String::from_utf8_lossy(&body));
            assert!(body.len() <= 2048 - b"read_forge".len());
            let text = std::str::from_utf8(&body).expect("file answer");
            assert!(text.contains(path));
            assert!(text.ends_with("[file truncated]"));
            let (_, prefix) = text.split_once(":\n").expect("file metadata");
            let prefix = prefix.strip_suffix("\n[file truncated]").expect("visible cut");
            let prefix =
                prefix.split_once("\nread_forge what=file rendered size ").map_or(prefix, |(content, _)| content);
            assert!(contents[index].starts_with(prefix) && !prefix.is_empty());
            if max_bytes.is_some() {
                assert_eq!(prefix.len(), 64);
            }
        }
    }
}

fn adopt_repository(world: &mut World, project: u32, name: &[u8], key: u8) {
    adopt_repository_as(world, project, name, key, temper_engine_domain_forge::Role::Owned);
}

fn adopt_repository_as(world: &mut World, project: u32, name: &[u8], key: u8, role: temper_engine_domain_forge::Role) {
    adopt_repository_home(world, project, name, key, role, false);
}

fn adopt_repository_home(
    world: &mut World,
    project: u32,
    name: &[u8],
    key: u8,
    role: temper_engine_domain_forge::Role,
    home: bool,
) {
    use temper_engine_domain_forge as forge;
    world.driver.send(Event::Party(PartyInput::Application {
        scope: people::ApplicationScope::Project(project),
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: world.owner,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: engine::Application::Forge(forge::Ask::Adopt(forge::Adoption {
            project,
            home,
            forge: 1,
            host: b"forge.example:3847".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: name.into(),
            checks: Box::new([]),
            ci: true,
            landing: b"main".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role,
        })),
    }));
    world.driver.settle();
    let reply = world.driver.delivered.iter().rev().find(|delivery| {
        matches!(delivery,
        Delivery::Application { to, .. } | Delivery::WebReply { to, .. }
            if *to == ReplyTo::new(Token::new(u64::from(key))))
    });
    assert!(
        matches!(
            reply,
            Some(Delivery::Application {
                outcome: Some(engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_))),
                ..
            })
        ),
        "repository adopted in project {project}: {reply:?}"
    );
}

#[test]
fn a_settings_charter_proposes_large_settings_from_a_note() {
    use serde_json::json;
    let mut world = note_world();
    let run = world.chat(SETTINGS_TEMPLATE, world.owner, 20);
    let settings = reference_settings(&mut world, &run);
    let body = settings.to_string();
    assert!(body.len() > 23_000, "reference-sized settings: {}", body.len());
    let (note, revision) = settings_note(&mut world, &run, &body);
    assert_eq!(world.head().number, 1, "note assembly applies nothing");
    let input = json!({"against":1,"reason":REASON,"note":{"name":note,"revision":revision}});
    let (answer, error) = bounded_call(&mut world, &run, 100, b"propose_settings", &input);
    assert!(!error, "{}", String::from_utf8_lossy(&answer));
    let proposal = std::str::from_utf8(&answer)
        .expect("proposal answer")
        .strip_prefix(&format!("proposed as t{}/", run.task))
        .expect("proposal")
        .split_whitespace()
        .next()
        .expect("proposal number")
        .parse()
        .expect("number");
    let review = world.review(&run, proposal);
    let core::documents::ProposalAction::Settings { review: Some(review), .. } = review.action else {
        panic!("whole settings review")
    };
    assert_eq!(
        usize::try_from(review.items.len()).expect("review length"),
        settings["items"].as_array().expect("items").len()
    );
    assert_eq!(world.head().number, 1, "review applies nothing");
    world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2, "one acceptance makes one revision");
    assert_submitted_settings(&mut world, &run, &settings);
}

fn assert_submitted_settings(world: &mut World, run: &engine::Assignment, settings: &serde_json::Value) {
    use serde_json::json;
    let (record, _) = settings_whole(&mut world.driver, run, 200, json!({"revision":2}));
    assert!(record.contains("charter"));
    let accepted = world
        .settings_rows()
        .into_iter()
        .find_map(|row| {
            if let s::Record::Revision { history: false, revision } = row {
                (revision.head.number == 2).then_some(revision)
            } else {
                None
            }
        })
        .expect("accepted revision");
    assert_eq!(accepted.items.len() + accepted.applications.len(), settings["items"].as_array().expect("items").len());
    for (at, item) in settings["items"].as_array().expect("items").iter().enumerate() {
        let (text, _) = settings_whole(
            &mut world.driver,
            run,
            30_000 + u32::try_from(at).expect("item") * 100,
            json!({"setting":item["setting"]}),
        );
        let (_, text) = text.split_once('\n').expect("setting heading");
        let value = serde_json::Deserializer::from_str(text)
            .into_iter::<serde_json::Value>()
            .next()
            .expect("setting value")
            .expect("setting JSON before application status");
        let mut expected = item["set"].clone();
        if item["setting"]["kind"] == "landing-rule" && expected.get("pull_request").is_none() {
            expected["pull_request"] = json!(true);
        }
        assert_eq!(value, expected, "whole value: {}", item["setting"]);
    }
}

fn reference_settings(world: &mut World, run: &engine::Assignment) -> serde_json::Value {
    use serde_json::json;
    let reference: serde_json::Value =
        serde_json::from_str(temper_docs::reference::SETTINGS).expect("reference settings");
    let mut items = Vec::new();
    for (at, item) in reference["items"].as_array().expect("reference items").iter().enumerate() {
        if item["setting"]["kind"] == "charter" {
            let number = item["setting"]["number"].as_u64().expect("charter number");
            let mut value = settings_charter(&mut world.driver, run, 1 + u32::try_from(at).expect("item") * 3, 2);
            value["number"] = json!(number);
            let stock = crate::stock::defaults(10_660);
            let charter = crate::reference_settings::charter(&stock, u32::try_from(number).expect("charter number"));
            value["name"] = json!(charter.name.as_deref().map(|name| std::str::from_utf8(name).expect("stock name")));
            let mut instructions = vec![std::str::from_utf8(&charter.policy.instructions).expect("stock instructions")];
            for part in &charter.parts {
                instructions.push(std::str::from_utf8(&part.instructions).expect("stock part"));
            }
            value["instructions"] = json!(instructions.join("\n\n"));
            // The fixture has no parts; transport preserves every part's words together.
            // Keep the fixture's model and authority.
            items.push(json!({"setting":item["setting"],"set":value}));
        }
    }
    for (at, setting) in
        [json!({"kind":"template","number":2}), json!({"kind":"rules"}), json!({"kind":"policy","number":1})]
            .into_iter()
            .enumerate()
    {
        let mut value = settings_value(
            &mut world.driver,
            run,
            5000 + u32::try_from(at).expect("item") * 100,
            json!({"setting":setting}),
        );
        if setting["kind"] == "template" {
            value["llm"] = json!({"account":null,"main":{"model":"scripted","effort":null},"subagents":[]});
        }
        items.push(json!({"setting":setting,"set":value}));
    }
    for item in reference["items"].as_array().expect("reference items") {
        if item["setting"]["kind"] == "landing-rule" {
            items.push(item.clone());
        }
    }
    // One setting exceeds a call even before its JSON framing and escaped quotes.
    items[0]["set"]["instructions"] = json!(format!(
        "{}{}",
        items[0]["set"]["instructions"].as_str().expect("instructions"),
        " Continue carefully.".repeat(200)
    ));
    items[1]["set"]["instructions"] = json!(format!(
        "{}{}",
        items[1]["set"]["instructions"].as_str().expect("instructions"),
        " Review carefully.".repeat(200)
    ));
    json!({"items":items})
}

fn bounded_call(
    world: &mut World,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &serde_json::Value,
) -> (Box<[u8]>, bool) {
    let input = input.to_string();
    // Init's output 48,000 leaves 63,740 payload bytes.
    assert!(input.len() <= 63_740, "call exceeds configured payload ceiling: {}", input.len());
    host_tool(&mut world.driver, run, completion, tool, input.as_bytes())
}

fn settings_note(world: &mut World, run: &engine::Assignment, body: &str) -> (u64, u32) {
    use serde_json::json;
    let mut name = 0;
    let mut revision = 0;
    let chars: Vec<char> = body.chars().collect();
    for (at, chunk) in chars.chunks(2000).enumerate() {
        let mut input = json!({"scope":{"kind":"goal","project":PROJECT,"goal":run.task},"description":"work: settings","body":chunk.iter().collect::<String>()});
        if at > 0 {
            input["name"] = json!(name);
            input["recalled"] = json!(revision);
            input["first"] = json!(2);
            input["remove"] = json!(0);
            input["join"] = json!(true);
        }
        let (answer, error) = bounded_call(world, run, 1000 + u32::try_from(at).expect("chunk"), b"note", &input);
        assert!(!error, "{}", String::from_utf8_lossy(&answer));
        // The store supplies the same durable note identity and revision the write answered.
        let entry = world
            .driver
            .store
            .rows
            .values()
            .find_map(|row| {
                if let engine::Record::Core(core::Record::Notes(jig_domain_notes::Record::Entry(entry))) = row {
                    Some(entry)
                } else {
                    None
                }
            })
            .expect("saved note");
        name = entry.name;
        revision = entry.revision;
    }
    (name, revision)
}

fn note_world() -> World {
    let mut bounds = limits();
    bounds.notes.body_bytes = 65_536;
    bounds.journal.transcript_bytes = 131_072;
    bounds.loads.bytes = 131_072;
    bounds.loads.reply_bytes = 131_072;
    bounds.loads.transcript_bytes = 131_072;
    bounds.authority.segments = 8;
    bounds.call_records = 64;
    bounds.forge.named_calls = 64;
    World::with_limits(settings_config(), &bounds)
}

fn says_no_empty_change(answer: &[u8]) {
    let answer = String::from_utf8_lossy(answer).to_lowercase();
    for forbidden in ["nothing has changed", "nothing changed", "changes nothing"] {
        assert!(!answer.contains(forbidden), "tool or message says {forbidden}: {answer}");
    }
}

#[test]
fn no_answer_an_asking_run_hears_says_nothing_changed() {
    use serde_json::json;
    let mut world = World::stock();
    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    let (inventory, _) = see_whole(&mut world.driver, &run, 1, "settings");
    says_no_empty_change(inventory.as_bytes());
    let (charter, _) = see_whole(&mut world.driver, &run, 10, "settings charter 2");
    says_no_empty_change(charter.as_bytes());
    let input = json!({"action":"write","body":"# How this project works\n\nPush each complete change."});
    let (answer, error) = host_tool(&mut world.driver, &run, 20, b"document", input.to_string().as_bytes());
    assert!(!error, "{}", String::from_utf8_lossy(&answer));
    says_no_empty_change(&answer);
    let (_, value) = charter.split_once('\n').expect("charter heading");
    let mut value: serde_json::Value = serde_json::from_str(value.trim()).expect("charter JSON");
    value["instructions"] = json!("Push each complete change.");
    let items = json!([{ "setting":{"kind":"charter","number":2},"set":value }]);
    let input = json!({"against":1,"reason":REASON,"items":items});
    let (answer, error) = host_tool(&mut world.driver, &run, 21, b"propose_settings", input.to_string().as_bytes());
    assert!(!error, "{}", String::from_utf8_lossy(&answer));
    says_no_empty_change(&answer);
    let proposal = std::str::from_utf8(&answer)
        .expect("proposal UTF-8")
        .strip_prefix(&format!("proposed as t{}/", run.task))
        .expect("proposal")
        .split_once(' ')
        .expect("proposal holder")
        .0
        .parse()
        .expect("proposal number");
    world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
    let next = world.next(&run);
    assert_heard(&next, b"accepted: revision 2 made");
    for assignment in [&run, &next] {
        let smith_domain::Event::Start(start) = temper_engine_smith::start(
            (assignment, temper_engine_domain_world::observed_run::copy_charter(assignment.charter())),
            None,
            None,
            ReplyTo::new(Token::new(99)),
            Token::new(assignment.task),
            smith_domain::Window { turns: 1, bytes: 100_000 },
            &smith_agent_world::LIMITS.run,
        ) else {
            panic!("smith start")
        };
        for message in start.messages {
            says_no_empty_change(&message.text);
        }
    }
}

#[test]
fn a_member_reads_and_proposes_a_whole_model_inline_or_from_a_note() {
    use serde_json::json;
    for from_note in [false, true] {
        let mut configuration = if from_note { settings_config() } else { config() };
        configuration.core.defaults.models[0].number = 4;
        configuration.core.defaults.models[0].shown = Some(b"Scripted model".as_slice().into());
        let mut bounds = limits();
        // A model edit retains one old version per charter, including the settings charter.
        bounds.settings.versions =
            u32::try_from(configuration.core.defaults.charters.len()).expect("one old version per charter");
        bounds.notes.body_bytes = 65_536;
        bounds.journal.transcript_bytes = 131_072;
        bounds.loads.bytes = 131_072;
        bounds.loads.reply_bytes = 131_072;
        bounds.loads.transcript_bytes = 131_072;
        bounds.authority.segments = 8;
        bounds.call_records = 64;
        bounds.forge.named_calls = 64;
        let mut world = World::with_limits(configuration, &bounds);
        let member = world.member();
        let run = world.chat(if from_note { SETTINGS_TEMPLATE } else { ASK_TEMPLATE }, member, 20);
        let selector = json!({"kind":"model","number":4});
        let (text, _) = model_read(&mut world, &run, 1, None);
        assert!(text.starts_with("model 4, revision 1\n"), "{text}");
        let (_, body) = text.split_once('\n').unwrap();
        let before: serde_json::Value = serde_json::from_str(body.trim()).unwrap();
        assert_eq!(before["shown"], "Scripted model");
        let mut after = before.clone();
        after["shown"] = json!("Careful model");
        after["model"]["output_price"] = json!(2);
        let items = json!([{"setting":selector,"set":after}]);
        let input = if from_note {
            let (name, revision) = settings_note(&mut world, &run, &json!({"items":items}).to_string());
            json!({"against":1,"reason":"New prices and shown name","note":{"name":name,"revision":revision}})
        } else {
            json!({"against":1,"reason":"New prices and shown name","items":items})
        };
        let (answer, error) = bounded_call(&mut world, &run, 100, b"propose_settings", &input);
        assert!(!error, "{}", String::from_utf8_lossy(&answer));
        let answer = std::str::from_utf8(&answer).unwrap();
        let proposal = answer
            .strip_prefix(&format!("proposed as t{}/", run.task))
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(world.head().number, 1, "a proposal waits for acceptance");
        world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
        assert_eq!(world.head().number, 2, "one acceptance makes one revision");
        let (text, _) = model_read(&mut world, &run, 200, None);
        let (_, body) = text.split_once('\n').unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(body.trim()).unwrap(), after);
        let (history, _) = model_read(&mut world, &run, 300, Some(2));
        assert!(history.contains("Careful model") && history.contains("was: default"), "{history}");
        let mut next = after.clone();
        next["shown"] = json!("Model for careful work");
        let proposal = propose(&mut world.driver, &run, 400, 2, &json!([{"setting":selector,"set":next}]));
        world.decide(&run, proposal, 22, people::ProposalDecision::Accept, people::Running::Stays);
        assert_eq!(world.head().number, 3);
        let (history, _) = model_read(&mut world, &run, 500, Some(3));
        assert!(history.contains("Careful model") && history.contains("Model for careful work"), "{history}");
        let revision = world
            .settings_rows()
            .into_iter()
            .find_map(|row| match row {
                s::Record::Revision { history: false, revision } if revision.head.number == 3 => Some(revision),
                _ => None,
            })
            .unwrap();
        let item = revision.items.iter().find(|item| item.setting == s::Setting::Model(4)).unwrap();
        let s::Replaced::Value(s::Value::Model(replaced)) = &item.replaced else { panic!("previous model") };
        assert_eq!(replaced.shown.as_deref(), Some(b"Careful model".as_slice()));
        assert_eq!(replaced.model.output_price, 2);
    }
}

fn model_read(world: &mut World, run: &engine::Assignment, completion: u32, revision: Option<u32>) -> (String, u32) {
    if run.charter == SETTINGS_CHARTER {
        let input = revision.map_or_else(
            || serde_json::json!({"setting":{"kind":"model","number":4}}),
            |number| serde_json::json!({"revision":number}),
        );
        settings_whole(&mut world.driver, run, completion, input)
    } else {
        let address = revision.map_or_else(|| "settings model 4".into(), |number| format!("revision {number}"));
        see_whole(&mut world.driver, run, completion, &address)
    }
}

#[test]
fn an_owners_follow_proposal_is_accepted_kept_and_read_after_restart() {
    use serde_json::json;
    use temper_engine_domain_forge as forge;

    let mut bounds = stock_limits();
    bounds.tasks.spec_bytes = 4096; // Resolve the followed way along with its change rule.
    let mut world = World::with_limits(config(), &bounds);
    world.driver.forge = Some(temper_engine_domain_world::forge_stand::ForgeStand::with(&[
        (b"org", b"source", 12),
        (b"org", b"target", 13),
    ]));
    adopt_repository_as(&mut world, PROJECT, b"source", 28, forge::Role::Context);
    adopt_repository(&mut world, PROJECT, b"target", 29);
    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    let follow = json!({"source":{"forge":1,"repository":12},"target":{"forge":1,"repository":13},"owner":{"person":OWNER_PERSON},"check":{"workflow":".forgejo/workflows/vsr-tests.yml","artifact":"results","format":"junit"}});
    let items = json!([{"setting":{"kind":"follow","project":PROJECT,"number":1},"set":follow}]);
    let proposal = propose(&mut world.driver, &run, 1, 1, &items);
    assert_eq!(world.head().number, 1, "a proposal changes no setting");
    let review = world.review(&run, proposal);
    let core::documents::ProposalAction::Settings { review: Some(settings), .. } = review.action else {
        panic!("follow review")
    };
    assert_eq!(settings.items.len(), 1);
    assert_eq!(settings.items.get(0).unwrap().setting, s::Setting::Application { kind: 12, scope: PROJECT, number: 1 });
    world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2);
    let mut expected = follow;
    expected["source"]["branch"] = json!("main");
    expected["source"]["paths"] = json!([]);
    expected["target"]["branch"] = json!("main");
    expected["start"] = json!("owner");
    let (text, _) = see_whole(&mut world.driver, &run, 2, "settings follow 1");
    assert!(text.contains("vsr-tests.yml"), "accepted follow kept and readable: {text}");
    let read: serde_json::Value = serde_json::from_str(text.lines().nth(1).expect("follow JSON")).unwrap();
    assert_eq!(read, expected);
    let next = world.next(&run);
    assert_heard(&next, b"accepted: revision 2 made");
    restart_stock_world(&mut world, &next);
    assert_eq!(world.head().number, 2);
    let (text, _) = see_whole(&mut world.driver, &next, 10, "settings follow 1");
    let read: serde_json::Value = serde_json::from_str(text.lines().nth(1).expect("restored follow JSON")).unwrap();
    assert_eq!(read, expected);
}

#[test]
fn an_owners_dependency_proposal_is_accepted_kept_and_read_after_restart_and_target_removal() {
    use serde_json::json;
    let mut world = repository_projects();
    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    let dependency = json!({"project":2});
    let items = json!([{"setting":{"kind":"dependency","project":PROJECT,"number":1},"set":dependency}]);
    let proposal = propose(&mut world.driver, &run, 1, 1, &items);
    assert_eq!(world.head().number, 1);
    let review = world.review(&run, proposal);
    let core::documents::ProposalAction::Settings { review: Some(settings), .. } = review.action else {
        panic!("dependency review")
    };
    assert_eq!(settings.items.len(), 1);
    assert_eq!(settings.items.get(0).unwrap().setting, s::Setting::Application { kind: 13, scope: PROJECT, number: 1 });
    world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2);
    let (text, _) = see_whole(&mut world.driver, &run, 2, "settings dependency 1");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("dependency JSON")).unwrap(),
        dependency
    );
    let next = world.next(&run);
    assert_heard(&next, b"accepted: revision 2 made");
    restart_stock_world(&mut world, &next);
    let (text, _) = see_whole(&mut world.driver, &next, 10, "settings dependency 1");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("restored dependency JSON")).unwrap(),
        dependency
    );
    world.ask(
        world.owner,
        22,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(2),
            jig_domain_contract::ops::Op::RemoveProject { grace: None },
        ),
    );
    assert_eq!(world.reply(22), &people::Reply::Outcome(people::Outcome::ProjectRemoved { project: 2 }));
    // Deletion may still be draining; the dependency is retained throughout it and a restart.
    let (text, error) = host_tool(&mut world.driver, &next, 11, b"see", br#"{"address":"settings dependency 1"}"#);
    assert!(!error);
    let text = std::str::from_utf8(&text).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("removed target dependency JSON"))
            .unwrap(),
        dependency
    );
    restart_stock_world(&mut world, &next);
    let (text, error) = host_tool(&mut world.driver, &next, 12, b"see", br#"{"address":"settings dependency 1"}"#);
    assert!(!error);
    let text = std::str::from_utf8(&text).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("removed target after restart JSON"))
            .unwrap(),
        dependency
    );
}

#[test]
fn agents_setting_is_owned_accepted_read_and_restored() {
    use serde_json::json;
    let mut world = World::stock();
    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    let (stock, _) = see_whole(&mut world.driver, &run, 1, "settings agents");
    assert!(stock.contains("the stock"), "{stock}");
    assert!(stock.contains("2147483648"), "{stock}");
    let limits = json!({"window":1_048_576,"output":8192,"reasoning_item":65_536,"head_ms":60_000,"idle_ms":300_000,"oversized":"fail"});
    let value = json!({"profile":{"policy.max_turns":900},"endpoints":{"openai":limits},"fallback":limits});
    let items = json!([{"setting":{"kind":"agents"},"set":value}]);
    let proposal = propose(&mut world.driver, &run, 2, 1, &items);
    world.decide(&run, proposal, 21, people::ProposalDecision::Accept, people::Running::Stays);
    assert_eq!(world.head().number, 2);
    let (text, _) = see_whole(&mut world.driver, &run, 3, "settings agents");
    assert_eq!(serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("agents JSON")).unwrap(), value);
    let next = world.next(&run);
    assert_heard(&next, b"accepted: revision 2 made");
    restart_stock_world(&mut world, &next);
    let (text, _) = see_whole(&mut world.driver, &next, 10, "settings agents");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text.lines().nth(1).expect("restored agents JSON")).unwrap(),
        value
    );
}
