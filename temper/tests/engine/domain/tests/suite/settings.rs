//! Settings cross the root's journal and real store, including cold restoration.
#[path = "settings/kinds.rs"]
mod kinds;

use crate::stock;
use temper_engine_domain_world::journal_limits as journal;

use jig_domain_authority as authority;
use jig_domain_core::{self as core, settings as s};
use jig_domain_people as people;
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Event, Key, PartyInput, Record};
use temper_engine_domain_world::{
    direct::Driver, forge_routes::SETTINGS_CHARTER, host_tool::host_tool, store::Store, walking,
};

const SEED: u64 = 9761;
const SETTINGS_TEMPLATE: u32 = 12;
// Restoration keeps two archived revisions.
const HISTORY: u32 = 2;
// Holds stock charter 5's shared instructions and four parts through restoration.
const STOCK_RUN_BYTES: u32 = 32_768;
const POLICY_NUMBER: u32 = 1;

pub(super) fn stock_config() -> engine::Config {
    let mut config = walking::config(SEED);
    let llm = jig_protocol_config::Llm {
        endpoints: Box::new([]),
        models: (walking::models())
            .into_iter()
            .enumerate()
            .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                first_read: None,
                number: u32::try_from(at).expect("bounded fixture models") + 1,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
            })
            .collect(),

        providers: Box::new([]),
    };
    let workers = config.core.defaults.workers.clone();
    let providers = config.core.defaults.providers.clone();
    config.core.defaults =
        temper_engine_service_stock::stock::with_models(llm.models.clone(), stock_limits().tasks.result_bytes);
    config.core.defaults.workers = workers;
    config.core.defaults.providers = providers;
    config.core.connectors = Box::new([1]);
    config.core.seed_projects = Box::new([]);
    config.core.owners[0].project = people::DEPLOYMENT;
    config
}

pub(super) fn stock_limits() -> engine::Limits {
    let mut limits = walking::limits();
    // Room for the stock policy and the world's settings charter, with fourteen grants.
    limits.authority.grants = 16;
    limits.authority.executors = temper_engine_domain_world::kinds::STOCK_EXECUTORS;
    limits.tasks.executor_kinds = temper_engine_domain_world::kinds::STOCK_EXECUTORS;
    limits.authority.roles = 4;
    limits.documents.grants = 16;
    limits.documents.executors = temper_engine_domain_world::kinds::STOCK_EXECUTORS;
    limits.notes.scopes = 32;
    // Room for the stock charters and the world's settings charter.
    limits.tasks.charters = 17;
    limits.journal.writes = journal::WALKING_WRITES;
    limits.journal.run_bytes = STOCK_RUN_BYTES;
    // The page and its per-row payload hold charter 5's instructions and parts.
    limits.loads.transcript_bytes = STOCK_RUN_BYTES;
    limits.loads.bytes = STOCK_RUN_BYTES;
    limits.loads.reply_bytes = STOCK_RUN_BYTES;
    limits
}

fn deployment_without_projects() -> Driver {
    let limits = stock_limits();
    let mut driver = Driver::cold(Store::with_limits(&limits), stock_config(), &limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}

fn set_policy_tools(policy: &mut authority::Policy, tools: authority::Tools) {
    for role in &mut policy.roles {
        role.authority.tools.0 &= tools.0;
    }
    policy.roles[0].authority.tools = tools;
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn an_owner_of_a_deployment_with_no_project_makes_one_from_policy_1() {
    let mut driver = deployment_without_projects();
    let llm = jig_protocol_config::Llm {
        endpoints: Box::new([]),
        models: (walking::models())
            .into_iter()
            .enumerate()
            .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                first_read: None,
                number: u32::try_from(at).expect("bounded fixture models") + 1,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
            })
            .collect(),

        providers: Box::new([]),
    };
    let defaults =
        temper_engine_service_stock::stock::with_models(llm.models.clone(), stock_limits().tasks.result_bytes);
    let mut rules = defaults.rules;
    let mut policy = defaults.policies.get(&POLICY_NUMBER).expect("stock policy 1").clone();
    let widened = authority::Tools(1023);
    assert_ne!(policy.policy.ceiling.tools, widened);
    rules.ceiling.tools = widened;
    policy.policy.ceiling.tools = widened;
    set_policy_tools(&mut policy.policy, widened);
    driver.send(Event::Party({
        let change = Box::new(s::Change {
            against: 1,
            items: Box::new([
                s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(s::Value::Rules(Box::new(rules))) },
                s::Item {
                    setting: s::Setting::Policy(POLICY_NUMBER),
                    edit: s::Edit::Set(s::Value::Policy(Box::new(policy))),
                },
            ]),
            running: s::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(30)),
                    sign_in: driver.session(),
                    key: [30; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [30; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::default(),
        }
    }));
    driver.settle();
    assert_eq!(head(&driver).number, 2, "the deployment owner changed both settings");
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(31)),
                sign_in: driver.session(),
                key: [31; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject {
                name: "First-project".into(),
                policy: POLICY_NUMBER,
                maker: None,
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert!(driver.delivered.iter().any(|delivery| matches!(
        delivery,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::ProjectMade { project: 1 }), .. }
    )));
    let Some(Record::Core(core::Record::People(people::Stored::Policy { value, .. }))) =
        driver.store.rows.get(&Key::Core(core::Key::People(people::Key::Policy(1))))
    else {
        panic!("the first project's policy is committed")
    };
    assert_eq!(value.ceiling.tools, widened.0);
    // A project without a home can open an Ask temper conversation, not a copy chat.
    let mut chat = jig_test_profile::fixtures::people_member(b"Use the widened tools", 0);
    chat.executor = people::TaskExecutor::Agent { charter: 11 };
    chat.flags.conversation = true;
    chat.flags.ended_by = people::EndedBy::Requester;
    chat.authority.tools = widened.0;
    chat.budget = people::Budget::AsAllowed { cap: None };
    let reply = Token::new(32);
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(reply),
                sign_in: driver.session(),
                key: [32; 16],
            },
            people::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([chat])) },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.pump(); // An admitted agent task awaits a worker's capacity.
    let answer = driver.delivered.iter().find_map(|delivery| match delivery {
        Delivery::WebReply { to, reply: answer, .. } if *to == ReplyTo::new(reply) => Some(answer),
        _ => None,
    });
    let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = answer else {
        panic!("the first project admits its owner's task: {answer:?}");
    };
    let task = driver.task(*first).expect("the admitted task is live");
    assert_eq!(task.project, 1);
    assert_eq!(task.authority.tools.0, widened.0);
}

#[path = "settings/b2.rs"]
mod b2;

#[test]
fn a_stock_chat_funds_an_advisor_and_a_change_with_two_repairs() {
    b2::story();
}

fn started(history: u32) -> Driver {
    let mut limits = walking::limits();
    limits.settings.history = history;
    let mut driver = Driver::cold(Store::new(), walking::config(SEED), &limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}
fn rule_value(minimum: u64) -> s::Value {
    let mut rules = walking::config(SEED).core.defaults.rules;
    rules.minimum_run_spend = minimum;
    s::Value::Rules(Box::new(rules))
}
fn rules(minimum: u64) -> s::Item {
    s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(rule_value(minimum)) }
}
pub(super) fn change(driver: &mut Driver, against: u32, key: u8, item: s::Item) {
    driver.send(Event::Party({
        let change = Box::new(s::Change { against, items: Box::new([item]), running: s::Running::Stays });
        PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: driver.session(),
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [key; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::default(),
        }
    }));
    driver.settle();
}
fn head(driver: &Driver) -> &s::Head {
    driver
        .store
        .rows
        .values()
        .find_map(|row| {
            if let Record::Core(core::Record::Core(core::CoreRecord::Settings(s::Record::Revision {
                history: false,
                revision,
            }))) = row
            {
                Some(&revision.head)
            } else {
                None
            }
        })
        .expect("newest held revision")
}
fn read_rules(driver: &mut Driver, revision: u32) -> core::reads::SettingDocument {
    driver.send(Event::Party(PartyInput::Read {
        reply_to: ReplyTo::new(Token::new(990)),
        sign_in: driver.session(),
        read: Box::new(core::reads::Read::Setting {
            project: None,
            setting: s::Setting::Rules,
            revision,
            proposal: None,
        }),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::Read { answer: core::reads::Answer::Setting(document), .. } = delivery {
                Some(*document.clone())
            } else {
                None
            }
        })
        .expect("current setting read")
}
#[test]
fn changed_settings_restore_before_accounts_and_survive_a_restart() {
    let mut driver = started(HISTORY);
    change(&mut driver, 1, 5, rules(2));
    let mut restarted = Driver::cold(driver.take_store(), walking::config(SEED), &walking::limits());
    restarted.settle();
    restarted.sign_in();
    restarted.settle();
    let mut ranges: Vec<_> = restarted.loads.iter().map(|(_, range)| range.clone()).collect();
    ranges.dedup(); // Settings can span several pages before the next range begins.
    assert_eq!(
        ranges.into_iter().take(3).collect::<Vec<_>>(),
        vec![
            engine::Range::Core(engine::CoreRange::Deployment),
            engine::Range::Core(engine::CoreRange::Settings),
            engine::Range::Core(engine::CoreRange::Accounts)
        ]
    );
    assert_eq!(read_rules(&mut restarted, 2).value, Some(rule_value(2)));
}
#[test]
fn a_stock_reviewer_reads_and_gives_a_verdict_but_cannot_delegate() {
    b2::reviewer();
}

#[test]
fn a_changes_delegates_read_the_coding_words_without_settings_or_message_tools() {
    b2::changes_without_settings_or_message();
}

// The host boundary is real here: JSON goes to smith's decoder and the core's
// document goes back through smith's ctl-shared renderer, over the root's fleet.
fn settings_agent_config(allowed: bool) -> engine::Config {
    let mut config = walking::config(SEED);
    let mut settings = config.core.defaults.charters[0].clone();
    settings.number = SETTINGS_CHARTER;
    settings.policy.tools = jig_domain_tasks::Tools(1536);
    settings.policy.instructions = b"Read and propose settings.".as_slice().into();
    settings.policy.modify = false;
    settings.policy.agents = false;
    config.core.defaults.charters = Box::new([config.core.defaults.charters[0].clone(), settings]);
    let mut template = config.core.defaults.templates[1].clone();
    template.number = SETTINGS_TEMPLATE;
    template.shown = b"settings".as_slice().into();
    template.executor = people::TemplateExecutor::Charter(SETTINGS_CHARTER);
    config.core.defaults.templates =
        Box::new([config.core.defaults.templates[0].clone(), config.core.defaults.templates[1].clone(), template]);
    config.core.defaults.rules.ceiling.delegation.kinds =
        Box::new([authority::Executor::Charter(1), authority::Executor::Charter(SETTINGS_CHARTER)]);
    for project in &mut config.core.seed_projects {
        project.policy.policy.ceiling.delegation.kinds.clone_from(&config.core.defaults.rules.ceiling.delegation.kinds);
        for role in &mut project.policy.policy.roles {
            role.authority.delegation.kinds.clone_from(&config.core.defaults.rules.ceiling.delegation.kinds);
        }
    }
    if allowed {
        config.core.defaults.rules.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
        for project in &mut config.core.seed_projects {
            project.policy.policy.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
            for role in &mut project.policy.policy.roles {
                role.authority.tools.0 |= core::ToolFamilies::JIG.settings;
            }
        }
    }
    // The deployment owner creates the project through the root, acquiring
    // its project role within the fixture's existing owner and holding bounds.
    config.core.owners[0].project = people::DEPLOYMENT;
    let mut policy = config.core.seed_projects[0].policy.clone();
    policy.permissions = Box::new([]);
    config.core.seed_projects = Box::new([]);
    config.core.defaults.policies.insert(1, policy).expect("one default policy");
    config
}

fn settings_agent(allowed: bool) -> (Driver, engine::Assignment) {
    let mut limits = walking::limits();
    limits.tasks.charters = 2;
    limits.tasks.executor_kinds = 2;
    limits.authority.executors = 2;
    limits.documents.executors = 2;
    let config = settings_agent_config(allowed);
    let template = config.core.defaults.templates[2].clone();
    let mut driver = Driver::configured(Store::with_limits(&limits), [config, settings_agent_config(allowed)], &limits);
    driver.hello(Token::new(7));
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(991)),
                sign_in: driver.session(),
                key: [91; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Settings-project".into(), policy: 1, maker: None },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver.period();
    driver.settle();
    let mut ask = walking::configured_chat(
        &jig_test_profile::fixtures::Creating::new(&walking::config(SEED).core, limits.tasks.tree_tasks),
        &driver.store.rows,
        driver.env.limits.tasks.tree_tasks,
        1,
        b"Read settings",
    );
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        panic!("settings chat")
    };
    let people::TemplateExecutor::Charter(charter) = template.executor else { panic!("settings template") };
    batch[0].executor = people::TaskExecutor::Agent { charter };
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(992)),
                    sign_in: driver.session(),
                    key: [92; 16],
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
    let run = driver.last_assignment();
    assert_eq!(run.charter, SETTINGS_CHARTER);
    (driver, run)
}

fn owner_reviews_run_proposal(driver: &mut Driver, task: u64, proposal: u64) {
    driver.send(Event::Party(PartyInput::Read {
        reply_to: ReplyTo::new(Token::new(995)),
        sign_in: driver.session(),
        read: Box::new(core::reads::Read::Proposal { proposer: people::Proposer::Task(task), proposal }),
    }));
    driver.settle();
    let mut reviewed = false;
    for delivery in &driver.delivered {
        if let Delivery::Read { answer: core::reads::Answer::Document(document), .. } = delivery
            && let core::documents::Document::Proposal(document) = document.as_ref()
            && let core::documents::ProposalAction::Settings { against, review: Some(review), .. } = &document.action
        {
            assert_eq!((*against, review.newest), (1, 1));
            let item = review.items.get(0).expect("reviewed charter");
            let Some(s::Value::Charter(charter)) = &item.would_be else { panic!("proposed charter") };
            assert_eq!(charter.policy.instructions.as_ref(), b"Read settings and report.");
            reviewed = true;
        }
    }
    assert!(reviewed, "the owner reads the real settings review");
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(996)),
                sign_in: driver.session(),
                key: [96; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: Some(people::Running::Stays),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let mut accepted = false;
    for delivery in &driver.delivered {
        if let Delivery::WebReply {
            reply:
                people::Reply::Outcome(people::Outcome::ProposalDecided {
                    choice: people::ProposalChoice::Accepted, ..
                }),
            ..
        } = delivery
        {
            accepted = true;
        }
    }
    assert!(accepted, "the owner's acceptance passes through the root");
}

#[test]
fn a_run_reads_the_settings_and_proposes_a_change_an_owner_accepts() {
    use jig_domain_tasks as tasks;
    let (mut driver, run) = settings_agent(true);
    let original = driver.store.rows.clone();
    let (inventory, error) = host_tool(&mut driver, &run, 1, b"settings", br"{}");
    assert!(!error);
    assert!(inventory.starts_with(b"newest revision 1\n"));
    let (charter, error) =
        host_tool(&mut driver, &run, 2, b"settings", br#"{"setting":{"kind":"charter","number":1},"revision":1}"#);
    assert!(!error);
    assert!(charter.starts_with(b"charter 1, revision 1\n"));
    assert_eq!(driver.store.rows, original, "settings reads save no call record or other row");
    let charter = std::str::from_utf8(&charter).expect("charter text");
    let (_, value) = charter.split_once('\n').expect("value line");
    let value = value.strip_suffix("end\n").expect("whole charter fits this page").trim();
    assert!(value.contains("Complete the task within its authority."));
    let value = value.replace("Complete the task within its authority.", "Read settings and report.");
    let proposal_json = format!(
        "{{\"against\":1,\"reason\":\"clarify the task\",\"items\":[{{\"setting\":{{\"kind\":\"charter\",\"number\":1}},\"set\":{value}}}]}}"
    );
    let (proposed, error) = host_tool(&mut driver, &run, 3, b"propose_settings", proposal_json.as_bytes());
    assert!(!error, "{}", String::from_utf8_lossy(&proposed));
    let text = std::str::from_utf8(&proposed).expect("proposal text");
    let proposal: u64 = text
        .strip_prefix(&format!("proposed as t{}/", run.task))
        .expect("proposal number")
        .split_once(" for the deployment's owners to decide: ")
        .map(|(number, _)| number)
        .expect("owners")
        .parse()
        .expect("number");
    assert_eq!(
        text,
        format!(
            "proposed as t{}/{proposal} for the deployment's owners to decide: it waits as a card in this chat and in Needs you, and nothing changes until an owner accepts it. Tell the person so, without t{}/{proposal}.",
            run.task, run.task
        )
    );
    owner_reviews_run_proposal(&mut driver, run.task, proposal);
    let before = driver.store.rows.clone();
    // A retry under the same read name is fresh even after a write changed settings.
    let (inventory, error) = host_tool(&mut driver, &run, 1, b"settings", br"{}");
    assert!(!error);
    assert!(inventory.starts_with(b"newest revision 2\n"));
    assert_eq!(driver.store.rows, before);
    driver.answer(Token::new(7), run.task, run.attempt, 0, tasks::End::Parked, engine::Parts::none());
    driver.settle();
    let next = driver.last_run();
    assert_ne!(next.attempt, run.attempt);
    let smith_domain::Event::Start(smith_domain::Start { messages, .. }) = temper_engine_smith::start(
        (&next.assignment, next.fitted.charter),
        None,
        None,
        ReplyTo::new(Token::new(997)),
        Token::new(run.task),
        smith_domain::Window { turns: 1, bytes: 100_000 },
        &smith_agent_world::LIMITS.run,
    ) else {
        panic!("smith start")
    };
    let mut heard = false;
    for message in &messages {
        heard |= message.text.as_ref() == b"accepted: revision 2 made";
    }
    assert!(heard, "the next run hears the accepted revision in its starting inbox");
}
