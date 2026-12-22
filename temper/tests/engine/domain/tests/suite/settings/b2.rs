//! The stock funds a chat's advisor and a coordinator's change at init's default model prices.
use super::*;
use jig_domain_tasks as tasks;
use smith_domain_run::charter::Tools;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{fixtures, forge_stand::ForgeStand, protocol};

const K: u64 = 13_512; // Sol: C = ceil((1,048,576 × 2,000 + 128,000 × 10,000) / 1,000,000), K = 4C.
const CHANNEL: Token = Token::new(7);

use super::stock::{self, box_model};

// Writes for the stock B2 world's sixteen tasks, people and fleet.
const B2_WRITES: u32 = 12_186;

fn configuration() -> engine::Config {
    let mut config = stock_config();
    let model = box_model();
    let llm = jig_protocol_config::Llm {
        endpoints: Box::new([]),
        models: (Box::new([model.clone()]))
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

    config.charter_bindings = temper_engine_service_vocabulary::settings::charter_bindings(stock::engine());
    config.core.settings.endpoints = Box::new([jig_domain_core::EndpointFacts {
        direct: Box::new([]),
        providers: Box::new([]),
        number: model.endpoint,
        dialect: model.dialect,
        program: model.program.clone(),
    }]);
    config.core.settings.models = Box::new([model]);
    config.core.seed_projects = walking::config(SEED).core.seed_projects;
    config.core.seed_projects[0].policy =
        config.core.defaults.policies.get(&POLICY_NUMBER).expect("stock policy 1").clone();
    config.core.owners[0].project = 1;
    let deployment = Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 1,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Exact }]),
        approvals: Box::new([]),
    }]);
    config.kinds_stock = engine::landing_stock(deployment.as_slice(), &skein_lib::Map::with_capacity(0), 2, 4);
    config
}

fn limits() -> engine::Limits {
    let mut limits = stock_limits();
    limits.waits.question = Duration::from_secs(1);
    limits.tasks.tasks = 16;
    limits.tasks.project_tasks = 16;
    limits.tasks.tree_tasks = 16;
    limits.tasks.funders = 8;
    limits.tasks.depth = 4;
    limits.tasks.delegates = 4;
    limits.tasks.references = 4;
    limits.tasks.batch = 2;
    limits.tasks.parameters = 8;
    limits.tasks.spec_bytes = 4096;
    limits.tasks.result_bytes = 512;
    limits.tasks.message_bytes = 4096;
    limits.tasks.inbox_bytes = 8192;
    limits.tasks.inbox_messages = 8;
    limits.tasks.run_inbox = 8;
    limits.tasks.authority_grants = 16;
    limits.tasks.executor_kinds = 14;
    // The stock's read plus six change grants narrow to eight repository patterns (200 bytes).
    limits.tasks.authority_bytes = 256;
    limits.tasks.authority_segments = 8;
    limits.tasks.contract_choices = 2;
    limits.authority.segments = 8;
    limits.authority.batch = 2;
    limits.authority.requirements = 4;
    limits.authority.facts = 4;
    limits.authority.writes = 2;
    // The request carrier holds the stock's fourteen grants and fourteen executor kinds.
    limits.people.amendment_bytes = 2048;
    limits.people.inbox_tasks = 32;
    limits.people.inbox_recipients = 32;
    limits.fleet.slots = 4;
    limits.fleet.attempts = 4;
    limits.fleet.workstreams = 4;
    limits.forge.tasks = 16;
    limits.forge.client.answer_bytes = 32_768; // The home includes the complete stock implementer instructions.
    limits.journal.deliveries = 128;
    limits.journal.held = 512;
    // Holds the stock goal agent's instructions, four parts and resolved model.
    limits.journal.run_bytes = 32_768;
    limits.journal.result_bytes = 1024;
    limits.journal.transcript_bytes = 32768;
    limits.loads.transcript_bytes = 32768;
    limits.loads.reply_bytes = 32768;
    limits.brief.sections = 8;
    limits.brief.gather = Duration::from_secs(30); // Allow the review brief's rate-limited pull read.
    limits.brief.read_bytes = 512;
    limits.brief.budgets.task = 384;
    limits.brief.budgets.pull = 384;
    limits.brief.budgets.ci = 384;
    limits.brief.brief_bytes = 1024;
    limits.call_records = 8;
    limits.journal.writes = B2_WRITES;
    limits
}

fn assigned(driver: &Driver, task: u64) -> Option<engine::Assignment> {
    for delivery in driver.delivered.iter().rev() {
        if let Delivery::Assigned { assignment, .. } = delivery
            && assignment.task == task
        {
            return Some(assignment.as_ref().clone());
        }
    }
    None
}

fn child_run(driver: &mut Driver, parent: u64) -> engine::Assignment {
    for _ in 0..30 {
        for delivery in driver.delivered.iter().rev() {
            if let Delivery::Assigned { assignment, .. } = delivery
                && let Some(task) = driver.task(assignment.task)
                && task.requester == tasks::Party::Task(parent)
                && task.ended_at.is_none()
            {
                return assignment.as_ref().clone();
            }
        }
        // The finite forge rate window and evidence polls use simulated time.
        driver.fire_at(Duration::from_nanos(driver.env.now.as_nanos() + 1_000_000_000));
        driver.pump();
    }
    let delegates = driver
        .task(parent)
        .into_iter()
        .flat_map(|row| row.delegates.iter())
        .filter_map(|task| driver.task(*task))
        .map(|row| (row.number, &row.phase, row.executor(), &row.numbers))
        .collect::<Vec<_>>();
    panic!("child of {parent} was not admitted: {delegates:?}");
}

fn delegate(driver: &Driver, chat: u64, words: &[u8], descendants: u32, spend: u64) -> engine::Delegate {
    let mut value = fixtures::report_delegate(words, Box::new([]));
    value.contract = tasks::Contract::Report { words: 512 };
    let parent = driver.task(chat).expect("director or coordinator");
    value.executor = parent.executor();
    value.authority = parent.authority.clone();
    value.authority.budget.spend = spend;
    value.authority.delegation.tasks = descendants;
    value.authority.delegation.depth = if descendants == 0 { 0 } else { 2 };
    value
}

fn call(driver: &mut Driver, run: &engine::Assignment, number: u64, tool: engine::Tool) -> engine::CallAnswer {
    fixtures::tool_call(driver, run, number, tool);
    driver.pump();
    driver.answered(number).expect("tool answered").clone()
}

fn send_end(driver: &mut Driver, run: &engine::Assignment, result: tasks::TaskResult) {
    assert_eq!(run.run.budget, K, "each agent has a full K run");
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        K,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
}

fn finish(driver: &mut Driver, run: &engine::Assignment, result: tasks::TaskResult) {
    send_end(driver, run, result);
    driver.pump();
}

fn inbox(driver: &Driver, target: u64, from: u64, kind: &tasks::MessageKind, words: &[u8]) -> bool {
    for word in &driver.task(target).expect("inbox target").inbox {
        if word.from == tasks::Party::Task(from) && &word.kind == kind && word.words.as_ref() == words {
            return true;
        }
    }
    false
}

fn chat() -> (Driver, engine::Assignment) {
    chat_in([configuration(), configuration()])
}

const B2_WAY: &str = "headline = 'B2 work'\nstart = 'director'\n[tasks.director]\nexecutor = { agent = 'chat' }\ntracked = true\ndelegates = { advisor = {}, coordinator = {}, asking = {}, review = {} }\n[tasks.advisor]\nexecutor = { agent = 'chat' }\n[tasks.coordinator]\nexecutor = { agent = 'chat' }\ndelegates = { change = {} }\n[tasks.asking]\nexecutor = { agent = 'ask-temper' }\n[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";

type MethodFile = (Box<[u8]>, Box<[u8]>);

fn method(config: &engine::Config) -> Vec<MethodFile> {
    let mut way = B2_WAY.to_owned();
    let mut files = Vec::new();
    let coordinator = config.core.defaults.charters.iter().any(|row| row.number == SETTINGS_CHARTER);
    let director = if coordinator { 5 } else { 17 };
    for (number, name) in [
        (director, "chat"),
        (2, "implementer"),
        (4, "reviewer"),
        (11, "ask-temper"),
        (SETTINGS_CHARTER, "settings-agent"),
    ] {
        let Some(charter) = config.core.defaults.charters.iter().find(|row| row.number == number) else { continue };
        let path = format!(".temper/charters/{name}.md");
        let settings = if number == 5 { "goal" } else { name };
        let header = format!("+++\nsettings = '{settings}'\n+++\n");
        let instructions =
            if number == 2 { charter.policy.instructions.as_ref() } else { b"Follow the B2 fixture's script." };
        files
            .push((path.into_bytes().into_boxed_slice(), skein_lib::bytes::concat(&[header.as_bytes(), instructions])));
        if number == SETTINGS_CHARTER {
            way = way.replace("review = {} }", "review = {}, settings = {} }");
            way.push_str("\n[tasks.settings]\nexecutor = { agent = 'settings-agent' }\n");
        }
    }
    files.push((b".temper/ways.toml".as_slice().into(), b"offer = ['b2']\n".as_slice().into()));
    files.push((b".temper/ways/b2.toml".as_slice().into(), way.into_bytes().into_boxed_slice()));
    files
}

fn chat_in(config: [engine::Config; 2]) -> (Driver, engine::Assignment) {
    let mut limits = limits();
    limits.tasks.charters = u32::try_from(config[0].core.defaults.charters.len()).expect("fixture charters fit");
    limits.tasks.executor_kinds = u32::try_from(config[0].core.defaults.rules.ceiling.delegation.kinds.len())
        .expect("fixture executor kinds fit");
    limits.authority.executors = limits.tasks.executor_kinds;
    limits.documents.executors = limits.tasks.executor_kinds;
    let files = method(&config[0]);
    let period_budget = config[0].core.defaults.rules.period_spend;
    let mut driver = Driver::configured(Store::with_limits(&limits), config, &limits);
    driver.period_sent = true;
    let mut greeting = protocol::hello_slots(CHANNEL, limits.fleet.slots, Box::new([]));
    let Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut greeting else {
        unreachable!("hello")
    };
    let model = box_model();
    hello.bounds.endpoints[0].endpoint = model.endpoint;
    hello.bounds.endpoints[0].window = model.window;
    hello.bounds.endpoints[0].output = model.output;
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = K;
    hello.bounds.message_bytes = limits.tasks.message_bytes;
    hello.bounds.inbox = limits.tasks.run_inbox;
    driver.send(greeting);
    driver.settle();
    driver.send(Event::Party(PartyInput::Period { project: 1, period: 1, budget: period_budget, next: None }));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let files: Vec<_> = files.iter().map(|(path, words)| (path.as_ref(), words.as_ref())).collect();
    driver.adopt_way_home(40, &files, &[b"build"]);
    let mut work = temper_engine_domain_world::starting::call(Some(b"b2"));
    work.words = b"Advise, then land two dependent changes".as_slice().into();
    work.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    let task = driver.start_work(41, work);
    let chat = assigned(&driver, task).expect("director assigned");
    assert_eq!(chat.run.policy.model, box_model());
    assert_eq!(chat.run.budget, K);
    assert_eq!(driver.task(chat.task).expect("chat").numbers.budget, 24 * K);
    (driver, chat)
}

fn approve(driver: &mut Driver, worker: &engine::Assignment) {
    finish(
        driver,
        worker,
        tasks::TaskResult::Verdict {
            code: 1,
            fields: Box::new([]),
            words: b"Approved".as_slice().into(),
            raised: Box::new([]),
        },
    );
}

fn repair_change(driver: &mut Driver, coordinator: &engine::Assignment, number: u64, restart: &engine::Config) {
    let mut change = engine::ChangeCall::words(b"Repair twice, then land".as_slice().into(), None);
    change.recipe = Some(b"change".as_slice().into());
    let answer = call(
        driver,
        coordinator,
        number,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call: change, advisor: None, agree: None }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else {
        panic!("change admitted: {answer:?}");
    };
    let change = made[0].task;
    assert_eq!(
        driver.task(change).expect("procedure").authority.tools.0 & core::ToolFamilies::JIG.settings,
        coordinator.run.authority.tools.0 & core::ToolFamilies::JIG.settings,
        "the change keeps its requester's settings family"
    );
    assert_eq!(driver.task(change).expect("procedure").numbers.budget, 5 * K);
    let mut worker = child_run(driver, change);
    assert_eq!(
        worker.run.policy.instructions.as_ref(),
        configuration()
            .core
            .defaults
            .charters
            .iter()
            .find(|charter| charter.number == 2)
            .expect("assembled charter 2")
            .policy
            .instructions
            .as_ref(),
        "the producer reads the stock coding instructions"
    );
    let tasks::Parameter::Bytes { value: branch, .. } = &driver.task(worker.task).expect("producer").spec.parameters[2]
    else {
        panic!("branch");
    };
    let branch = branch.clone();
    let mut workers = Vec::new();
    for round in 0..3 {
        assert_eq!(change_delegate_tools(&worker, true), Tools { inspect: true, modify: true, shell: true });
        assert_eq!(worker.charter, 2);
        assert!(worker.run.policy.shell, "the producer and repairs share the stock implementer's shell grant");
        assert_eq!(worker.run.policy.model, box_model());
        workers.push(worker.task);
        let pushed = push_checked(driver, &worker, &branch, round == 0, round == 2);
        let result = tasks::TaskResult::Change {
            raised: Box::new([]),
            title: jig_domain_tasks::ChangeTitle::new(b"Change".as_slice().into()),
            connector: 1,
            kind: 2,
            resource: forge::tag(1, 2),
            words: b"pushed".as_slice().into(),
        };
        if round == 0 {
            send_end(driver, &worker, result);
            wait_retired(driver, worker.task);
            restart_after_delegate(driver, restart, worker.task, change, &branch, pushed);
            driver.pump();
        } else {
            finish(driver, &worker, result);
        }
        worker = child_run(driver, change);
    }
    assert_eq!(worker.charter, 4);
    assert!(!change_delegate_tools(&worker, false).shell, "the stock reviewer has no Smith shell grant");
    assert!(!worker.run.policy.shell, "the stock reviewer has no shell in its run policy");
    assert!(matches!(worker.run.contract, tasks::Contract::Verdict { .. }), "one review follows both repairs");
    workers.push(worker.task);
    workers.sort_unstable();
    workers.dedup();
    assert_eq!(workers.len(), 4, "producer, two distinct repairs and one review");
    approve(driver, &worker);
    for _ in 0..30 {
        for stored in driver.store.rows.values() {
            if let Record::Forge { row } = stored
                && let forge::Stored::ChangeHot(row) = row.as_ref()
                && row.task == change
            {
                assert_eq!(row.change.repairs, 2);
                if matches!(row.change.state, temper_engine_domain_forge_change::State::Landed { .. })
                    && driver.store.rows.contains_key(&Key::Core(core::Key::Tasks(tasks::Key::Ended(change))))
                {
                    return;
                }
            }
        }
        // Pull evidence is polled; a push does not rewrite the engine's cached CI.
        driver.fire_at(Duration::from_nanos(driver.env.now.as_nanos() + 1_000_000_000));
        driver.pump();
    }
    panic!(
        "the change lands after two repairs and its review: {:?}",
        driver.root.forge().change(change).map(|row| &row.change.state)
    );
}

fn push_checked(driver: &mut Driver, worker: &engine::Assignment, branch: &[u8], first: bool, passing: bool) -> u64 {
    use jig_domain_host::{AskAnswer, LinkDown};
    use temper_engine_forge_world::translate::commit;
    use temper_protocol_worker_wire::v1::{Admit, Answer, CEILINGS, Record as _};

    let item = &worker.workspace.repositories[0];
    let repository = item.provider.repository;
    let (expected, head) = driver.forge.as_mut().expect("peer").prepare_checked_push(repository, branch, passing);
    assert_eq!(expected.is_none(), first, "the producer creates the branch and repairs push over its tip");
    let (ask, event) = driver.protocol.admit(
        (CHANNEL, worker.task, worker.attempt),
        Admit {
            merge_base: None,
            finish_hook: false,
            documents: None,
            documents_parent: None,
            claims: None,
            offer: None,
            rewind: false,
            tag: item.tag,
            branch: branch.into(),
            expected: expected.map(commit),
            commit: commit(head),
        },
    );
    driver.send(event);
    driver.pump();
    let answer = driver.delivered.iter().find_map(|delivery| match delivery {
        Delivery::Link { channel, down: LinkDown::Asked { number, answer: AskAnswer::Bytes(bytes), .. } }
            if *channel == CHANNEL && *number == ask =>
        {
            Some(Answer::decode(&CEILINGS, &mut skein_lib::Reader::new(bytes)).expect("encoded push answer"))
        }
        _ => None,
    });
    assert_eq!(answer, Some(Answer::Admitted), "the worker must be admitted before moving the branch");
    driver.forge.as_mut().expect("peer").push_prepared(repository, branch, expected, head, passing);
    head
}

fn wait_retired(driver: &mut Driver, task: u64) {
    let ended = Key::Core(core::Key::Tasks(tasks::Key::Ended(task)));
    for _ in 0..200 {
        if driver.store.rows.contains_key(&ended) {
            return;
        }
        driver.advance(true);
    }
    panic!("task {task} retires: {:?}", driver.task(task).map(|row| &row.phase));
}

fn restart_after_delegate(
    driver: &Driver,
    config: &engine::Config,
    task: u64,
    holder: u64,
    branch: &[u8],
    pushed: u64,
) {
    assert!(driver.task(task).is_none(), "the producing delegate has retired");
    let saved = driver.store.rows.get(&Key::Forge(forge::Key::ChangeHot(holder))).expect("the change is kept");
    let Record::Forge { row } = saved else { unreachable!("forge row") };
    let forge::Stored::ChangeHot(change) = row.as_ref() else { unreachable!("kept change state") };
    assert_eq!(
        change.change.last_head,
        Some(temper_engine_forge_world::translate::commit(pushed)),
        "the producer's retired push is pinned before restart"
    );
    let commit = driver.store.header().commits;
    eprintln!("restart after delegate {task} retired at commit {commit}");
    let held = driver
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge::Stored::Hold(hold) if hold.task == holder => Some(hold.clone()),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("the procedure still holds its branch");
    assert_eq!(held.writer, None, "retiring the delegate erased its writer");
    for writer in [None, Some(forge::Writer::Run { task, attempt: 1 }), Some(forge::Writer::Lost { task, attempt: 1 })]
    {
        let mut store = driver.store.fork();
        if writer.is_some() {
            // The durable shapes deployments could retain before the release fix.
            let mut legacy = held.clone();
            legacy.writer = writer;
            store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Hold(legacy)) }]), Box::new([]));
        }
        let mut restarted = Driver::from_store_at(
            store,
            temper_engine_domain_world::oracle::config::copy(config),
            &driver.env.limits,
            driver.env.wall,
        );
        let files = method(config);
        let files: Vec<_> = files.iter().map(|(path, words)| (2, path.as_ref(), words.as_ref())).collect();
        let mut peer = ForgeStand::with_checks_and_files(&[(b"org", b"repo", 2)], &[b"build"], &files);
        // The peer survives the engine's crash: replay the already admitted push, not another worker ask.
        let (expected, commit) = peer.prepare_checked_push(2, branch, false);
        assert_eq!((expected, commit), (None, pushed), "the restarted engine sees the same prepared tip");
        peer.push_prepared(2, branch, expected, commit, false);
        restarted.forge = Some(peer);
        restarted.connect_forges();
        restarted.pump();
        assert_eq!(restarted.root.start_stop(), None, "restart of commit {commit}, writer {writer:?}");
        assert_eq!(restarted.root.start_phase(), None, "start completes at commit {commit}, writer {writer:?}");
        let repaired = restarted.store.rows.get(&Key::Forge(forge::Key::Hold(held.name.clone()))).expect("held branch");
        assert!(
            matches!(repaired, Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Hold(hold) if hold.writer.is_none())),
            "the fresh read durably erases the retired writer"
        );
        restarted.close();
    }
    assert_eq!(driver.store.header().commits, commit, "the restart changes only its copy");
}

fn change_delegate_tools(run: &engine::Assignment, message: bool) -> Tools {
    let families = core::ToolFamilies::JIG;
    assert_eq!(run.run.authority.tools.0 & families.settings, 0);
    assert_eq!(run.run.authority.tools.0 & families.message.0 != 0, message);
    let charter = temper_engine_smith::charter(run);
    let mut names: Vec<_> = charter.grants.host_tools.iter().map(|tool| tool.name.as_ref()).collect();
    names.sort_unstable();
    let mut expected = Vec::new();
    if message {
        expected.extend([b"introduce".as_slice(), b"mark_read", b"message"]);
    }
    expected.extend([b"read_ci".as_slice(), b"read_docs", b"read_forge", b"read_issues", b"read_task", b"read_ways"]);
    assert_eq!(names, expected);
    charter.grants.tools
}

fn asking_declarations() {
    for allowed in [true, false] {
        let mut config = [configuration(), configuration()];
        for config in &mut config {
            let families = core::ToolFamilies::JIG.settings | core::ToolFamilies::JIG.ask.0;
            config.core.defaults.rules.ceiling.tools.0 |= families;
            for project in &mut config.core.seed_projects {
                project.policy.policy.ceiling.tools.0 |= families;
                for role in &mut project.policy.policy.roles {
                    role.authority.tools.0 |= families;
                }
            }
        }
        let (mut driver, chat) = chat_in(config);
        let mut asking = delegate(&driver, chat.task, b"Ask temper", 0, K);
        asking.executor = tasks::Executor::Agent { charter: 11 };
        if !allowed {
            asking.authority.tools.0 &= !core::ToolFamilies::JIG.ask.0;
        }
        let asking = driver.recipe_member(chat.task, b"asking", asking);
        let engine::CallAnswer::Delegated(made) =
            call(&mut driver, &chat, 40, engine::Tool::Delegate { batch: Box::new([asking]) })
        else {
            panic!("asking run admitted")
        };
        let run = assigned(&driver, made[0].task).expect("asking run");
        let smith = temper_engine_smith::charter(&run);
        let names: Vec<_> = smith.grants.host_tools.iter().map(|tool| tool.name.as_ref()).collect();
        assert_eq!(
            names,
            if allowed {
                vec![b"see".as_slice(), b"document", b"remember", b"propose_settings"]
            } else {
                vec![b"propose_settings".as_slice()]
            }
        );
        let original = driver.store.rows.clone();
        let (answer, error) = host_tool(&mut driver, &run, 1, b"see", br#"{"address":"me"}"#);
        assert!(error);
        if allowed {
            assert_eq!(answer.as_ref(), b"see me: not read: this chat has no person to read as.");
            assert_eq!(driver.store.rows, original, "see keeps no call record");
            let (answer, error) =
                host_tool(&mut driver, &run, 2, b"document", br##"{"action":"write","body":"# Title"}"##);
            assert!(error);
            assert_eq!(answer.as_ref(), b"document: Authority refused: missing note scope (task authority.notes)");
        } else {
            assert_eq!(answer.as_ref(), b"Authority needs proposal: tool family asking");
            assert_eq!(driver.store.rows, original, "a denied see keeps no call record");
        }
    }
}

pub(super) fn changes_without_settings_or_message() {
    asking_declarations();
    let mut config = [configuration(), configuration()];
    for config in &mut config {
        temper_engine_domain_world::forge_routes::add_settings_charter(&mut config.core.defaults);
        config
            .core
            .defaults
            .charters
            .iter_mut()
            .find(|charter| charter.number == SETTINGS_CHARTER)
            .expect("settings charter")
            .name = Some(b"settings-agent".as_slice().into());
        config.core.seed_projects[0].policy =
            config.core.defaults.policies.get(&POLICY_NUMBER).expect("policy 1").clone();
        let families = core::ToolFamilies::JIG.settings;
        config.core.defaults.rules.ceiling.tools.0 |= families;
        for project in &mut config.core.seed_projects {
            project.policy.policy.ceiling.tools.0 |= families;
            for role in &mut project.policy.policy.roles {
                role.authority.tools.0 |= families;
            }
        }
    }
    let restart = temper_engine_domain_world::oracle::config::copy(&config[1]);
    let (mut driver, chat) = chat_in(config);
    assert_ne!(chat.run.authority.tools.0 & core::ToolFamilies::JIG.settings, 0);
    assert!(
        temper_engine_smith::charter(&chat).grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"finding"),
        "director tool families: policy {:?}, authority {:?}",
        chat.run.policy.tools,
        chat.run.authority.tools
    );
    for tool in &temper_engine_smith::charter(&chat).grants.host_tools {
        assert!(tool.name.as_ref() != b"settings" && tool.name.as_ref() != b"propose_settings");
    }
    let mut settings = delegate(&driver, chat.task, b"Read settings", 0, K);
    settings.executor = tasks::Executor::Agent { charter: SETTINGS_CHARTER };
    let settings = driver.recipe_member(chat.task, b"settings", settings);
    let engine::CallAnswer::Delegated(made) =
        call(&mut driver, &chat, 40, engine::Tool::Delegate { batch: Box::new([settings]) })
    else {
        panic!("settings run admitted")
    };
    let settings = assigned(&driver, made[0].task).expect("settings run");
    assert_eq!(settings.charter, SETTINGS_CHARTER);
    for name in [b"settings".as_slice(), b"propose_settings"] {
        assert!(
            temper_engine_smith::charter(&settings).grants.host_tools.iter().any(|tool| tool.name.as_ref() == name)
        );
    }
    finish(
        &mut driver,
        &settings,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Settings read".as_slice().into() },
    );
    assert_ne!(chat.run.authority.tools.0 & core::ToolFamilies::JIG.message.0, 0);
    let coordinator = delegate(&driver, chat.task, b"Land a change", 5, 11 * K);
    let coordinator = driver.recipe_member(chat.task, b"coordinator", coordinator);
    let engine::CallAnswer::Delegated(made) =
        call(&mut driver, &chat, 42, engine::Tool::Delegate { batch: Box::new([coordinator]) })
    else {
        panic!("coordinator admitted");
    };
    let coordinator = assigned(&driver, made[0].task).expect("coordinator run");
    assert_ne!(coordinator.run.authority.tools.0 & core::ToolFamilies::JIG.message.0, 0);
    assert!(
        temper_engine_smith::charter(&coordinator)
            .grants
            .host_tools
            .iter()
            .any(|tool| tool.name.as_ref() == b"finding")
    );
    repair_change(&mut driver, &coordinator, 43, &restart);
}

pub(super) fn story() {
    let (mut driver, chat) = chat();
    let start = engine::StartCall {
        wake_mark: false,
        call: engine::ChangeCall::words(b"Advise".as_slice().into(), None),
        advisor: Some(true),
        agree: None,
    };
    let engine::CallAnswer::Delegated(made) =
        call(&mut driver, &chat, 42, engine::Tool::Start { batch: Box::new([start]) })
    else {
        panic!("advisor admitted");
    };
    let advisor = assigned(&driver, made[0].task).expect("advisor run");
    let report = [b'a'; 512];
    finish(&mut driver, &advisor, tasks::TaskResult::Report { raised: Box::new([]), words: report.as_slice().into() });
    wait_retired(&mut driver, advisor.task);
    assert!(inbox(
        &driver,
        chat.task,
        advisor.task,
        &tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }),
        &report
    ));
    let first = delegate(&driver, chat.task, b"D1", 5, 11 * K);
    let first = driver.recipe_member(chat.task, b"coordinator", first);
    let engine::CallAnswer::Delegated(made) =
        call(&mut driver, &chat, 43, engine::Tool::Delegate { batch: Box::new([first]) })
    else {
        panic!("coordinator admitted");
    };
    let first = assigned(&driver, made[0].task).expect("D1");
    let engine::CallAnswer::Sent { message: question, deferred: false, .. } = call(
        &mut driver,
        &first,
        44,
        engine::Tool::Message {
            target: chat.task,
            form: engine::MessageForm::Question,
            words: b"Green light?".as_slice().into(),
        },
    ) else {
        panic!("question admitted");
    };
    assert!(inbox(&driver, chat.task, first.task, &tasks::MessageKind::Question, b"Green light?"));
    driver.send(protocol::turn(CHANNEL, chat.task, chat.attempt, 1, 0, Some(question), b"Question read"));
    driver.settle();
    let due = driver.env.now.as_nanos() + driver.env.limits.waits.question.as_nanos();
    driver.fire_at(Duration::from_nanos(due));
    driver.settle();
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: first.task,
                    words: b"Go ahead".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Answer { question },
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(45)),
                    sign_in: driver.session(),
                    key: [45; 16],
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
    assert!(driver.delivered.iter().any(|entry| matches!(entry,
        Delivery::WebReply { to, reply: people::Reply::Outcome(people::Outcome::QuestionAnswered { task, question: answered, .. }) }
            if *to == ReplyTo::new(Token::new(45)) && *task == first.task && *answered == question
    )), "the person answered the forwarded question");
    assert!(inbox(&driver, first.task, chat.task, &tasks::MessageKind::Answer { question }, b"Go ahead"));
    repair_change(&mut driver, &first, 46, &configuration());
    let words = b"D1 landed".as_slice().into();
    finish(&mut driver, &first, tasks::TaskResult::Report { words, raised: Box::new([]) });
    // The coordinator's ending follows its change's rate-limited branch release.
    let ended = Key::Core(core::Key::Tasks(tasks::Key::Ended(first.task)));
    for _ in 0..30 {
        if driver.store.rows.contains_key(&ended) {
            break;
        }
        driver.fire_at(Duration::from_nanos(driver.env.now.as_nanos() + 1_000_000_000));
        driver.pump();
    }
    assert!(driver.store.rows.contains_key(&ended), "D1's ending settles after its branch release");
    assert_eq!(driver.store.header().tasks, 8, "chat, advisor, coordinator, procedure and four workers");
    let chat = driver.task(chat.task).expect("chat remains open");
    assert_eq!(
        chat.numbers.spent_below,
        6 * K,
        "the advisor and the five-agent coordinator tree settle full K charges"
    );
    assert_eq!(chat.run_reserved(), K, "the chat keeps its own full run allowance");
}

/// A review task supplies its verdict and narrower authority; the charter supplies
/// its workspace families.
pub(super) fn reviewer() {
    let (mut driver, chat) = chat();
    let mut review = delegate(&driver, chat.task, b"Review the named head", 0, K);
    review.executor = tasks::Executor::Agent { charter: 4 };
    review.contract = tasks::Contract::Verdict {
        choices: Box::new([
            tasks::Verdict { code: 1, words: 512, fields: Box::new([]), followups: 0 },
            tasks::Verdict { code: 2, words: 512, fields: Box::new([]), followups: 0 },
        ]),
    };
    review.authority.tools = tasks::Tools(jig_domain_core::ToolFamilies::JIG.read.0);
    review.authority.delegation.kinds = Box::new([]);
    let review = driver.recipe_member(chat.task, b"review", review);
    let answer = call(&mut driver, &chat, 42, engine::Tool::Delegate { batch: Box::new([review]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("review admitted: {answer:?}") };
    let review = assigned(&driver, made[0].task).expect("stock charter 4 offered and assigned");
    assert_eq!(review.charter, 4);
    assert_eq!(review.run.policy.model, box_model());
    assert_eq!(review.run.authority.tools, tasks::Tools(jig_domain_core::ToolFamilies::JIG.read.0));
    assert!(review.run.authority.delegation.kinds.is_empty());
    assert_eq!(review.run.authority.delegation.tasks, 0);
    let smith = temper_engine_smith::charter(&review);
    assert!(smith.grants.tools.inspect);
    assert!(!smith.grants.tools.modify);
    assert!(!smith.grants.tools.shell);
    assert!(!smith.grants.agents);
    assert!(smith.outcome.change.is_none());
    assert!(smith.outcome.report.is_none());
    assert_eq!(smith.outcome.verdicts.len(), 2);
    let answer = call(
        &mut driver,
        &review,
        43,
        engine::Tool::ReadNamed {
            repository: None,
            read: skein_forge::api::Read::Branch { branch: b"main".as_slice().into() },
        },
    );
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    let child = delegate(&driver, review.task, b"Forbidden delegation", 0, K);
    let answer = call(&mut driver, &review, 44, engine::Tool::Delegate { batch: Box::new([child]) });
    assert!(
        matches!(&answer, engine::CallAnswer::ToolDenied { findings, .. }
        if findings.contains(&authority::Finding::Tool)),
        "{answer:?}"
    );
    assert_eq!(driver.store.header().tasks, 2, "refused delegation creates no task");
    approve(&mut driver, &review);
    assert!(inbox(
        &driver,
        chat.task,
        review.task,
        &tasks::MessageKind::Result(tasks::ResultKind::Verdict { raised: Box::new([]), code: 1, fields: Box::new([]) }),
        b"Approved"
    ));
}
