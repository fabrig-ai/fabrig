//! Findings through the real root, decisions and restart (domain/areas.md, 8).
mod backstop;
mod holdings;
pub(super) mod home;
mod person;
mod proof;
mod raised;
mod saves;
use jig_domain_core::documents::{Watched, Window};
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{self as engine, Application, ApplicationAnswer, Delivery, Key, Record, Write};
use temper_engine_domain_forge::{self as forge, settings as s};
use temper_engine_domain_world::{
    direct::Driver,
    fixtures::{report_delegate, tool_call},
    kinds, protocol,
};

pub(super) fn limits() -> engine::Limits {
    let mut limits = kinds::limits();
    // Task, Holdings, Now and Ways fit beside one another.
    limits.brief.sections = 4;
    limits.people.requests = 512;
    limits.forge.applications = 512;
    limits.people.people = 4;
    limits.people.holdings = 4;
    limits.people.inbox_recipients = 512;
    limits.tasks.message_bytes = 128;
    limits.tasks.inbox_bytes = 4096;
    temper_engine_domain_world::fixtures::admit_person_reports(&mut limits, 0);
    limits.journal.transcript_bytes = 131_072;
    limits.loads.rows = 32;
    limits
}
pub(super) fn configuration() -> engine::Config {
    let mut config = kinds::configuration(&limits());
    config.kinds_stock = engine::landing_stock(&[], &skein_lib::Map::with_capacity(0), 1, 4);
    for template in &mut config.core.defaults.templates {
        if template.number == 1 {
            template.label = 3;
            template.budget = people::TemplateBudget::AsAllowed { cap: Some(100) };
        }
    }
    config
}
pub(crate) fn driver() -> (Driver, engine::Assignment) {
    driver_with_limits(&limits())
}
pub(crate) fn driver_with_limits(limits: &engine::Limits) -> (Driver, engine::Assignment) {
    configured_driver(limits, configuration(), 0, 1)
}
pub(crate) fn driver_for_holding_watches(limits: &engine::Limits) -> (Driver, engine::Assignment) {
    let mut limits = *limits;
    limits.tasks.executor_kinds = 2;
    limits.authority.executors = 2;
    limits.documents.executors = 2;
    let mut config = configuration();
    let kinds: Box<[_]> =
        Box::new([jig_domain_authority::Executor::Charter(1), jig_domain_authority::Executor::Role(0)]);
    config.core.defaults.rules.ceiling.delegation.depth = 2;
    config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.depth = 2;
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    for role in &mut policy.roles {
        role.authority.delegation.depth = 2;
        role.authority.delegation.kinds.clone_from(&kinds);
    }
    configured_driver(&limits, config, 0, 1)
}
const FINDING_WAY: &[u8] = br"
headline = 'Handle a finding'
start = 'goal'
[tasks.goal]
executor = { agent = 'fixture' }
tracked = true
";

pub(crate) fn goal_driver() -> (Driver, engine::Assignment) {
    goal_driver_with_limits(&limits())
}

pub(crate) fn goal_driver_with_limits(limits: &engine::Limits) -> (Driver, engine::Assignment) {
    let mut limits = *limits;
    limits.tasks.spec_bytes = limits.tasks.spec_bytes.max(512);
    limits.tasks.parameters = limits.tasks.parameters.max(2);
    let mut config = configuration();
    temper_engine_domain_world::fixtures::way_shapes(&mut config);
    admit_goal_issue(&mut config);
    config.core.defaults.charters.iter_mut().find(|row| row.number == 1).expect("fixture charter").name =
        Some(b"fixture".as_slice().into());
    let (mut driver, run) = configured_driver(&limits, config, 0, 1);
    driver.adopt_way_home(
        79,
        &[
            (b".temper/ways.toml", b"offer = ['finding']\n"),
            (b".temper/ways/finding.toml", FINDING_WAY),
            (b".temper/charters/fixture.md", b"+++\nsettings = 'fixture'\n+++\nHandle findings.\n"),
        ],
        &[],
    );
    (driver, run)
}

fn admit_goal_issue(config: &mut engine::Config) {
    use jig_domain_authority as authority;
    // Routing needs a tracked goal, whose issue opens in the fixture's home.
    const CREATE_ISSUE: u16 = 8;
    let home = temper_engine_domain_world::fixtures::adoption(1);
    let grant = authority::Grant {
        connector: config.core.connectors[0],
        kind: CREATE_ISSUE,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into(), home.host, home.owner]),
            last: authority::Last::Exact(home.name),
        },
    };
    config.core.defaults.rules.ceiling.grants = Box::new([grant.clone()]);
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.grants = Box::new([grant.clone()]);
    policy.projections = Box::new([grant]);
}

pub(crate) fn start_goal(driver: &mut Driver, key: u8, words: &[u8]) -> u64 {
    let mut work = temper_engine_domain_world::starting::call(Some(b"finding"));
    work.words = words.into();
    work.values.budget = Some(tasks::TemplateBudget::Amount(1));
    driver.start_work(key, work)
}

fn configured_driver(
    limits: &engine::Limits,
    config: engine::Config,
    previous_task: u64,
    charter: u32,
) -> (Driver, engine::Assignment) {
    let person_delegates =
        config.core.defaults.rules.ceiling.delegation.kinds.contains(&jig_domain_authority::Executor::Role(0));
    let restart = temper_engine_domain_world::oracle::config::copy(&config);
    let mut driver = Driver::cold(temper_engine_domain_world::store::Store::with_limits(limits), config, limits);
    driver.settle();
    let mut records =
        temper_engine_domain_world::fixtures::account_rows(&configuration().core.settings.llm_providers).into_vec();
    let mut header = driver.store.header();
    header.tasks = previous_task;
    records.push(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))));
    driver.store.seed(records.into_boxed_slice(), Box::default());
    // Keep the fixture's configured charters when reopening after seeding accounts.
    driver.reopen(restart);
    driver.settle();
    let mut offer = protocol::bounds();
    offer.message_bytes = offer.message_bytes.max(limits.tasks.message_bytes);
    driver.send(protocol::hello_with(Token::new(7), 0, 1, offer, Box::default()));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let mut ask = driver.chat_ask(1, b"look after findings");
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        panic!("chat ask")
    };
    batch[0].label = 3;
    batch[0].executor = people::TaskExecutor::Agent { charter };
    if person_delegates {
        batch[0].flags.ended_by = people::EndedBy::Standing;
        batch[0].flags.conversation = false;
    }
    batch[0].authority.delegation.kinds = if person_delegates {
        Box::new([people::Executor::Charter(charter), people::Executor::Role(0)])
    } else {
        Box::new([people::Executor::Charter(charter)])
    };
    batch[0].budget = people::Budget::Named;
    batch[0].authority.spend = 100;
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(1001)),
                    sign_in: driver.session(),
                    key: [31; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::default(),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert!(
        driver.delivered.iter().any(|d| matches!(d, Delivery::Assigned { .. })),
        "standing role created: {:?}",
        driver.delivered
    );
    let run = driver.last_assignment();
    (driver, run)
}
pub(crate) fn file(area: Option<&[u8]>) -> forge::FileFinding {
    forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Qa,
        severity: forge::Severity::High,
        area: area.map(Into::into),
        title: b"Broken test".as_slice().into(),
        body: b"reproduce from a fresh start".as_slice().into(),
        proof: None,
        proof_why: None,
    }
}
pub(crate) fn application(driver: &mut Driver, request: Application) -> ApplicationAnswer {
    application_as(driver, driver.session(), request)
}

fn application_as(driver: &mut Driver, sign_in: u64, request: Application) -> ApplicationAnswer {
    driver.serial += 1;
    let serial = driver.serial;
    let mut key = [0; 16];
    key[..8].copy_from_slice(&serial.to_be_bytes());
    let before = driver.delivered.len();
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(10_000 + serial)),
        sign_in,
        key,
        digest: [1; 32],
        carried: None,
        request,
    }));
    driver.settle();
    driver.delivered[before..]
        .iter()
        .find_map(|delivery| if let Delivery::Application { outcome, .. } = delivery { outcome.clone() } else { None })
        .unwrap_or_else(|| panic!("no finding outcome: {:?}", &driver.delivered[before..]))
}
pub(crate) fn settings(driver: &mut Driver, areas: Option<s::ProjectAreas>, triager: Option<s::AreaOwner>) {
    send_settings(driver, areas, triager);
    driver.settle();
}
fn send_settings(driver: &mut Driver, areas: Option<s::ProjectAreas>, triager: Option<s::AreaOwner>) {
    let mut items = vec![];
    if let Some(areas) = areas {
        items.push(kinds::item(14, 1, 1, &s::Value::ProjectAreas(areas)));
    }
    if let Some(owner) = triager {
        items.push(kinds::item(15, 1, 1, &s::Value::ProjectTriager(s::ProjectTriager { owner })));
    }
    driver.serial += 1;
    let serial = driver.serial;
    let mut key = [0; 16];
    key[..8].copy_from_slice(&serial.to_be_bytes());
    let items = items.into_boxed_slice();
    driver.send(engine::Event::Party({
        let kinds = kinds::decoded(&items);
        let change = Box::new(jig_domain_core::settings::Change {
            against: kinds::revision(&driver.store.rows),
            items,
            running: jig_domain_core::settings::Running::Stays,
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(serial)),
                    sign_in: driver.session(),
                    key,
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [2; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }
    }));
}
pub(crate) fn area(owner: s::AreaOwner) -> s::ProjectAreas {
    s::ProjectAreas {
        areas: Box::new([s::Area {
            name: b"tests".as_slice().into(),
            words: b"The test suite".as_slice().into(),
            owner,
        }]),
    }
}
pub(super) fn row(driver: &Driver, number: u32) -> &forge::Finding {
    let Some(Record::Forge { row }) = driver.store.rows.get(&Key::Forge(forge::Key::Finding { project: 1, number }))
    else {
        panic!("finding {number} missing")
    };
    let forge::Stored::Finding(row) = row.as_ref() else { panic!("finding family") };
    row
}
pub(super) fn restart(driver: &mut Driver, run: &engine::Assignment) {
    driver.reopen(driver.restart_configuration());
    driver.send(temper_engine_domain_world::protocol::hello(
        Token::new(7),
        Box::new([temper_engine_domain_world::protocol::hosting(
            run.task,
            run.attempt,
            jig_domain_link::Phase::Active,
        )]),
    ));
    driver.settle();
    driver.sign_in();
    driver.settle();
}
fn news(driver: &Driver, task: u64) -> Vec<&tasks::Word> {
    test_access::core(driver.root.test_engine())
        .tasks
        .task(task)
        .expect("live holder")
        .inbox
        .iter()
        .filter(|word| matches!(word.kind, tasks::MessageKind::News { .. }))
        .collect()
}
fn watch(driver: &mut Driver, state: Option<forge::FindingState>, mine: bool) {
    let sign_in = driver.session();
    watch_as(driver, sign_in, Token::new(900), state, mine);
}

fn watch_as(driver: &mut Driver, sign_in: u64, watcher: Token, state: Option<forge::FindingState>, mine: bool) {
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in,
        subject: Watched::Application {
            scope: people::ApplicationScope::Project(1),
            connector: 0,
            subject: Token::new(
                forge::findings_subject(1, forge::FindingsFilter::Triage { state, mine }).expect("triage key"),
            ),
        },
        window: Window { rows: 128, after: None },
    }));
    driver.settle();
}
fn documents(driver: &Driver) -> Vec<&forge::Findings> {
    driver
        .delivered
        .iter()
        .filter_map(|delivery| {
            if let Delivery::ForgeDocument { document, .. } = delivery
                && let forge::Document::Findings(document) = document.as_ref()
            {
                Some(document)
            } else {
                None
            }
        })
        .collect()
}

const PERSON_WATCHES: usize = 4;
const SUBSCRIPTION_ROOM: usize = 5;

fn four_person_fixture(fifth_tool_interest: bool) -> (Driver, engine::Assignment) {
    let mut limits = limits();
    limits.tasks.subscriptions = 4;
    limits.call_records = if fifth_tool_interest { 6 } else { 5 };
    limits.tasks.tasks = 5;
    limits.tasks.project_tasks = 5;
    limits.tasks.tree_tasks = 5;
    limits.tasks.depth = 2;
    limits.tasks.delegates = 4;
    limits.tasks.references = 4;
    limits.tasks.batch = 4;
    // Four delegates keep eight slots and five interests keep five more.
    // The first finding's news can wait as its own entry beside them.
    limits.tasks.inbox_messages = 14;
    limits.tasks.executor_kinds = 2;
    limits.authority.executors = 2;
    limits.authority.batch = 4;
    limits.documents.executors = 2;
    limits.people.inbox_tasks = 10;
    limits.people.inbox_entries = 4;
    let mut config = configuration();
    let kinds: Box<[_]> =
        Box::new([jig_domain_authority::Executor::Charter(1), jig_domain_authority::Executor::Role(0)]);
    config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    config.core.defaults.rules.ceiling.delegation.tasks = 5;
    config.core.defaults.rules.ceiling.delegation.depth = 2;
    config.core.defaults.rules.maximum_run_spend = 50;
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    policy.ceiling.delegation.tasks = 5;
    policy.ceiling.delegation.depth = 2;
    for role in &mut policy.roles {
        role.authority.delegation.kinds.clone_from(&kinds);
        role.authority.delegation.tasks = 5;
        role.authority.delegation.depth = 2;
    }
    configured_driver(&limits, config, 0, 1)
}

fn watch_four_person_tasks(driver: &mut Driver, run: &engine::Assignment) {
    let batch = (0..PERSON_WATCHES)
        .map(|_| {
            let mut question = report_delegate(b"Should we keep this rule?", Box::default());
            question.executor = tasks::Executor::Person(tasks::PersonAddress::Role(0));
            question.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
            question
        })
        .collect();
    tool_call(driver, run, 201, engine::Tool::Delegate { batch });
    let Some(engine::CallAnswer::Delegated(made)) = driver.answered(201).cloned() else {
        panic!("four person delegates: {:?}", driver.answered(201))
    };
    assert_eq!(made.len(), PERSON_WATCHES);
    for (index, made) in made.iter().enumerate() {
        let person = test_access::core(driver.root.test_engine()).tasks.task(made.task).expect("waiting person task");
        assert!(matches!(person.executor(), tasks::Executor::Person(_)));
        assert_eq!(person.phase, tasks::Phase::Active(tasks::Active::Due));
        assert!(person.person_wait().is_some());
        assert_eq!(person.person_answer(), None);
        assert_eq!(person.requester, tasks::Party::Task(run.task));
        let kind = tasks::SubscriptionKind::Task { target: made.task, held: true, result: true };
        let call = 202 + u64::try_from(index).expect("four subscription calls");
        tool_call(driver, run, call, engine::Tool::Subscribe { kind });
        assert!(
            matches!(driver.answered(call), Some(engine::CallAnswer::Subscribed { .. })),
            "subscription {call}: {:?}",
            driver.answered(call)
        );
    }
    let holder = test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("standing holder");
    assert_eq!(holder.flags.ended_by, tasks::EndedBy::Standing);
    assert_eq!(task_watches(&holder.subscriptions), PERSON_WATCHES);
}

fn task_watches(subscriptions: &[tasks::Subscription]) -> usize {
    subscriptions.iter().filter(|s| matches!(s.kind, tasks::SubscriptionKind::Task { .. })).count()
}

fn holder_waiting_on_four_people() -> (Driver, engine::Assignment) {
    let (mut driver, run) = four_person_fixture(false);
    watch_four_person_tasks(&mut driver, &run);
    assert_eq!(
        test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("holder live").subscriptions.len(),
        PERSON_WATCHES
    );
    (driver, run)
}

fn findings_subscriber(driver: &Driver, task: u64) -> Option<&forge::Subscriber> {
    driver.store.rows.values().find_map(|record| {
        if let Record::Forge { row } = record
            && let forge::Stored::Subscription(row) = row.as_ref()
            && row.task == task
            && row.topic == (forge::Topic::Findings { project: 1 })
        {
            Some(row)
        } else {
            None
        }
    })
}

fn assert_finding_subscription(driver: &Driver, task: u64) {
    let subscriber = findings_subscriber(driver, task).expect("forge findings subscriber");
    let subscriptions =
        &test_access::core(driver.root.test_engine()).tasks.task(task).expect("finding holder").subscriptions;
    assert_eq!(subscriptions.len(), SUBSCRIPTION_ROOM);
    assert!(subscriptions.iter().any(|s| s.number == subscriber.number));
    assert_eq!(task_watches(subscriptions), PERSON_WATCHES);
    assert!(news(driver, task).iter().any(|word| matches!(word.kind, tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes } if subscription == subscriber.number)));
}
#[test]
fn a_triager_waiting_on_four_people_takes_a_filing_and_its_news() {
    let (mut driver, run) = holder_waiting_on_four_people();
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    assert_eq!(row(&driver, 1).state, forge::FindingState::New);
    assert_eq!(crate::findings::finding_holder(&driver.root, 1, None), forge::Holder::Task(run.task));
    assert_finding_subscription(&driver, run.task);
    assert!(news(&driver, run.task).iter().any(|word| word.words.starts_with(b"Finding 1/1 is yours: Broken test\n")));
}
#[test]
fn an_area_owner_waiting_on_four_people_takes_a_hand_and_its_news() {
    let (mut driver, run) = holder_waiting_on_four_people();
    settings(&mut driver, Some(area(s::AreaOwner::Task(run.task))), Some(s::AreaOwner::Party(1)));
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    assert_eq!(news(&driver, run.task).len(), 0);
    assert_eq!(
        application(
            &mut driver,
            Application::HandFinding(forge::HandFinding {
                project: 1,
                number: 1,
                area: b"tests".as_slice().into(),
                why: b"your suite".as_slice().into(),
            })
        ),
        ApplicationAnswer::HandFinding(forge::HandFindingAnswer::Handed)
    );
    assert_eq!(row(&driver, 1).state, forge::FindingState::New);
    assert_eq!(crate::findings::finding_holder(&driver.root, 1, Some(b"tests")), forge::Holder::Task(run.task));
    assert_finding_subscription(&driver, run.task);
    assert!(news(&driver, run.task).iter().any(|word| {
        word.words.starts_with(b"Finding 1/1 is yours: Broken test\n")
            && word
                .words
                .windows(b"Handed on by party 1: your suite\n".len())
                .any(|w| w == b"Handed on by party 1: your suite\n")
    }));
}

#[test]
fn a_triager_holding_findings_first_watches_four_people() {
    let (mut driver, run) = four_person_fixture(false);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    let number = findings_subscriber(&driver, run.task).expect("findings subscribed first").number;
    assert_eq!(
        test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("holder live").subscriptions.len(),
        1
    );
    watch_four_person_tasks(&mut driver, &run);
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 2 })
    );
    assert_finding_subscription(&driver, run.task);
    let heard = news(&driver, run.task);
    assert_eq!(heard.len(), 2);
    assert!(heard[0].each, "the first finding keeps its own entry");
    assert!(!heard[1].each, "the second finding uses the reserved merged slot");
    for (word, finding) in heard.into_iter().zip([1, 2]) {
        assert!(word.words.starts_with(format!("Finding 1/{finding} is yours: Broken test\n").as_bytes()));
        assert_eq!(word.kind, tasks::MessageKind::News { subscription: number, class: tasks::NewsClass::Wakes });
    }
}

#[test]
fn a_holder_with_no_subscription_room_keeps_a_filing_unheard() {
    let (mut driver, run) = four_person_fixture(true);
    watch_four_person_tasks(&mut driver, &run);
    let kind = tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None };
    tool_call(&mut driver, &run, 206, engine::Tool::Subscribe { kind });
    assert!(matches!(driver.answered(206), Some(engine::CallAnswer::Subscribed { .. })));
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    assert_eq!(row(&driver, 1).state, forge::FindingState::New);
    assert_eq!(crate::findings::finding_holder(&driver.root, 1, None), forge::Holder::Task(run.task));
    assert_eq!(
        test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("holder live").subscriptions.len(),
        SUBSCRIPTION_ROOM
    );
    assert!(findings_subscriber(&driver, run.task).is_none());
    assert_eq!(news(&driver, run.task).as_slice(), &[] as &[&tasks::Word]);
    holdings::offer_and_hear(&mut driver, &run);
}

#[test]
fn filing_subscribes_and_tells_the_holder_in_that_decision_and_survives_restart() {
    let (mut driver, run) = driver();
    settings(&mut driver, Some(area(s::AreaOwner::Task(run.task))), Some(s::AreaOwner::Task(run.task)));
    assert_eq!(test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("role task").label, 3);
    let before = driver.transactions.len();
    let runs = driver.delivered.iter().filter(|d| matches!(d, Delivery::Assigned { .. })).count();
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(Some(b"tests")))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    let holder_task = test_access::core(driver.root.test_engine()).tasks.task(run.task).expect("holder");
    let subscription = holder_task
        .subscriptions
        .iter()
        .find(|row| matches!(row.kind, tasks::SubscriptionKind::Topic { connector: 0, .. }))
        .expect("root subscribed the task")
        .number;
    assert!(news(&driver, run.task).iter().any(|word| word.words.starts_with(b"Finding 1/1 is yours: Broken test\n") && matches!(word.kind, tasks::MessageKind::News { subscription: number, class: tasks::NewsClass::Wakes } if number == subscription)));
    assert!(driver.transactions[before..].iter().any(|writes| writes.iter().any(|write| matches!(write, Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(_)))) && writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) if row.number == run.task && row.subscriptions.iter().any(|s| s.number == subscription) && row.inbox.iter().any(|word| word.words.starts_with(b"Finding 1/1 is yours:"))))));
    assert_eq!(
        driver.delivered.iter().filter(|d| matches!(d, Delivery::Assigned { .. })).count(),
        runs,
        "no agent runs between filing and news"
    );
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 2 })
    );
    assert!(news(&driver, run.task).iter().any(|word| word.words.starts_with(b"Finding 1/2 is yours:")));
    let holding = holdings::delivered(&driver, 1, run.task, 1);
    assert_eq!(holding.line.as_ref(), b"qa, high, area tests: Broken test");
    let held = holding.clone();
    assert!(driver.transactions[before..].iter().any(|writes| {
        writes.iter().any(|write| matches!(write, Write::Save(Record::Forge { row })
            if matches!(row.as_ref(), forge::Stored::Finding(row) if row.number == 1 && row.holding.as_ref().is_some_and(|h| h.generation == 1 && h.holder == Some(run.task)))))
            && writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                if row.number == run.task && row.connector_holdings().contains(&held)))
    }), "both halves of the holding join the filing");
    let kept = row(&driver, 1).clone();
    restart(&mut driver, &run);
    assert_eq!(row(&driver, 1), &kept);
    assert_eq!(holdings::delivered(&driver, 1, run.task, 1), &held);
    assert_eq!(crate::findings::finding_holder(&driver.root, 1, Some(b"tests")), forge::Holder::Task(run.task));
}

#[test]
fn people_reads_triage_and_capacity_keep_their_rules() {
    let (mut driver, run) = driver();
    watch(&mut driver, Some(forge::FindingState::New), true);
    assert!(documents(&driver).last().expect("initial findings").rows.is_empty());
    driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: Token::new(900) }));
    driver.settle();
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 1 })
    );
    assert_eq!(documents(&driver).last().expect("marked at filing").rows[0].holder, forge::Holder::Role(0));
    holdings::settled(&driver, 1, 0);
    assert_eq!(driver.task(run.task).expect("standing task").connector_holdings(), []);
    assert!(
        test_access::core(driver.root.test_engine())
            .tasks
            .view_tasks()
            .iter()
            .all(|task| news(&driver, task.number).is_empty())
    );
    driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: Token::new(900) }));
    driver.settle();
    let marked = documents(&driver).len();
    settings(&mut driver, Some(area(s::AreaOwner::Party(1))), Some(s::AreaOwner::Party(1)));
    assert!(documents(&driver).len() > marked, "settings saves mark findings");
    assert_eq!(documents(&driver).last().expect("marked at save").rows[0].holder, forge::Holder::Party(1));
    driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: Token::new(900) }));
    driver.settle();
    let bad = application(&mut driver, Application::FileFinding(file(Some(b"unknown"))));
    let ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Refused(why)) = bad else {
        panic!("unknown area refused")
    };
    assert_eq!(why.words(1, 0, b"unknown").as_ref(), b"no area unknown in project 1; its areas: tests");
    assert_eq!(
        application(
            &mut driver,
            Application::TriageFinding(forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Backlog })
        ),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged)
    );
    assert_eq!(row(&driver, 1).state, forge::FindingState::Backlog);
    assert!(documents(&driver).last().expect("backlog mark").rows.is_empty());
    assert_eq!(
        application(
            &mut driver,
            Application::HandFinding(forge::HandFinding {
                project: 1,
                number: 1,
                area: b"tests".as_slice().into(),
                why: b"test scope".as_slice().into()
            })
        ),
        ApplicationAnswer::HandFinding(forge::HandFindingAnswer::Handed)
    );
    assert_eq!(
        application(
            &mut driver,
            Application::TriageFinding(forge::TriageFinding {
                project: 1,
                number: 1,
                act: forge::Triage::Drop(b"duplicate\nnot needed".as_slice().into())
            })
        ),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged)
    );
    assert_eq!(row(&driver, 1).reason.as_deref(), Some(b"duplicate\nnot needed".as_slice()));
    for number in 2..=256 {
        assert_eq!(
            application(&mut driver, Application::FileFinding(file(None))),
            ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number })
        );
    }
    assert_eq!(
        application(&mut driver, Application::FileFinding(file(None))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 257 })
    );
    assert!(!driver.store.rows.contains_key(&Key::Forge(forge::Key::Finding { project: 1, number: 1 })));
    let answer = application(&mut driver, Application::FileFinding(file(None)));
    assert_eq!(
        answer,
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Refused(forge::FindingRefusal::Full(256)))
    );
    assert_eq!(forge::FindingRefusal::Full(256).words(1, 0, b"").as_ref(), b"the project's findings are full: 256 new");
    let before = crate::findings::finding_read(&driver.root, 1, 257).expect("read full finding");
    driver.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(Token::new(899)),
        sign_in: driver.session(),
        scope: people::ApplicationScope::Project(1),
        query: engine::ForgeRead::Finding { project: 1, number: 257 },
    }));
    driver.settle();
    assert!(driver.delivered.iter().any(|delivery| matches!(delivery, Delivery::ForgeRead { answer: engine::ForgeReadAnswer::Finding(Some(value)), .. } if value.as_ref() == &before)));
    restart(&mut driver, &run);
    assert_eq!(crate::findings::finding_read(&driver.root, 1, 257), Some(before));
}

#[test]
fn a_route_tells_a_live_goal_but_refuses_a_chat() {
    let (mut driver, run) = goal_driver();
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    application(&mut driver, Application::FileFinding(file(None)));
    let request =
        Application::TriageFinding(forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Route(run.task) });
    assert_eq!(
        application(&mut driver, request),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Refused(forge::FindingRefusal::NoGoal))
    );
    let goal = start_goal(&mut driver, 80, b"fix finding");
    let before = driver.transactions.len();
    assert_eq!(
        application(
            &mut driver,
            Application::TriageFinding(forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Route(goal) })
        ),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged)
    );
    assert!(news(&driver, goal).iter().any(|word| word.words.starts_with(b"Finding 1/1 for you: Broken test\n")));
    let routed = row(&driver, 1);
    assert_eq!((routed.state, routed.goal), (forge::FindingState::Routed, Some(goal)));
    holdings::settled(&driver, 1, 1);
    assert!(
        driver.transactions[before..].iter().any(|writes| {
            writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Forge { row })
            if matches!(row.as_ref(), forge::Stored::Finding(row) if row == routed))
            }) && writes.iter().any(|write| {
                matches!(write,
                Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                if row.number == run.task && row.connector_holdings().is_empty())
            })
        }),
        "the route and jig's settlement are saved together"
    );
}

fn fixture_roster(root: &engine::Domain, scope: u32) -> jig_domain_contract::settings::Roster {
    use jig_domain_contract::settings::{Member, Roster};
    let people = &test_access::core(root.test_engine()).people;
    let holders = people.project_members(scope).unwrap_or_default();
    Roster {
        scope,
        members: holders
            .iter()
            .map(|holder| Member {
                number: holder.person,
                role: holder.role,
                kind: people.kind(holder.person).expect("member kind"),
                identity: people.identity(holder.person).expect("member identity").key.clone(),
            })
            .collect(),
    }
}

pub(crate) fn finding_read(root: &engine::Domain, project: u32, number: u32) -> Option<forge::FindingAnswer> {
    engine::finding_read(root, project, number, Some(&fixture_roster(root, project)))
}

pub(crate) fn findings_document(
    root: &engine::Domain,
    project: u32,
    party: u64,
    filter: forge::FindingsFilter,
) -> forge::Findings {
    engine::findings_document(root, project, party, filter, Some(&fixture_roster(root, project)))
}

pub(crate) fn finding_holder(root: &engine::Domain, project: u32, area: Option<&[u8]>) -> forge::Holder {
    engine::finding_holder(root, project, area, Some(&fixture_roster(root, project)))
}
