//! The joined project's census (temper/docs/design/client/pages/tasks.md, 4).
use jig_client::contract as c;
use jig_client_kit::harness::{App, ClientId, Front};
use jig_domain_authority as authority;
use jig_domain_contract::{
    ops::{Batch, Op},
    summary::Phase,
};
use jig_domain_host as host;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, ReplyTo, Token};
use temper_client_domain::{
    self as client, Address,
    pages::tasks::{RowsState, phase},
};
use temper_client_world::{
    app::{Root, Temper},
    fixtures,
    front::{self, Joint, account_acts},
};
use temper_engine_domain as engine;
use temper_engine_domain_world::{budget, direct::Driver, protocol, starting, store::Store, walking};

const PROJECT: u32 = 1;
const SLOTS: u32 = 2; // The running and closing attempts coexist.
const LIVE: u32 = 10; // Eight workers, one person task and one procedure.
const REQUESTS: u32 = 24; // Creations, worker controls, adoption and the client's session acts.
const SPEND: u64 = 20;
const EXECUTOR_KINDS: u32 = 3; // Agent, gathering and person.
const RETRY_DELAY: Duration = Duration::from_secs(3);
const WORKER: Token = fixtures::QUESTION_WORKER;
const PERSON: ClientId = ClientId(0);

#[test]
fn tasks_census_matches_the_project_summary_across_all_phases() {
    let mut front = joined();
    let driver = &mut front.engine;
    let ended = create(driver, 10, b"Finish this report", None);
    finish(
        driver,
        ended,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Finished".as_slice().into() },
            cancel_delegates: false,
        },
    );
    assert!(driver.task(ended).is_none());

    let idle = parked_chat(driver, 11, b"Wait for a message");
    let waiting = create(driver, 12, b"Wait for the parked report to finish", Some(idle));

    let stuck = create(driver, 13, b"Meet a run bound", None);
    exceed_output_bound(driver, stuck);
    stop(driver, 14, stuck);
    let held = driver.task(stuck).expect("bound hold");
    assert!(held.placed.is_some());
    assert!(matches!(held.phase, tasks::Phase::Held { why: tasks::Hold::Exceeded(_), .. }));

    let paused = parked_chat(driver, 15, b"Pause this chat");
    stop(driver, 16, paused);

    let retrying =
        [(17, b"Retry after a run failure".as_slice()), (18, b"Retry another report")].map(|(key, words)| {
            let task = create(driver, key, words, None);
            finish(driver, task, tasks::End::Failed(tasks::Class::Run));
            task
        });

    let person_task = person_task(driver);
    let running = create(driver, 21, b"Keep running this report", None);
    let closing = create(driver, 22, b"Close while the worker is still settling", None);
    let attempt = attempt(driver, closing);
    let procedure = procedure(driver);
    assert!(matches!(driver.task(person_task).expect("live person task").executor(), tasks::Executor::Person(_)));
    assert!(matches!(driver.task(procedure).expect("live procedure").executor(), tasks::Executor::Procedure { .. }));
    front.hold_cancel(closing, attempt);
    ask(
        &mut front.engine,
        23,
        Op::Cancel { task: closing, reason: b"No longer needed".as_slice().into(), grace: None },
    );

    // Both watches first open on the finished cast. Use the joined root-only pump
    // to deliver them at the same simulated instant, without a renderer.
    let mut root = Root::Person(Box::new(client::unlinked(&client_limits(), fixtures::SEED)));
    front.bind(PERSON, fixtures::PARTY);
    account_acts::event(
        &mut front,
        &mut root,
        Temper::start(
            Address::Tasks { project: PROJECT, task: None, view: client::address::TasksView::all(), raw: false },
            Vec::new(),
            0,
        ),
    );
    let driver = &front.engine;
    for task in retrying {
        assert!(matches!(driver.task(task).expect("retrying report").phase,
            tasks::Phase::Active(tasks::Active::BackingOff { until }) if driver.env.wall < until));
    }

    let page = root.person().pages().tasks().expect("Tasks page");
    assert_eq!(page.rows_state(), RowsState::Current);
    let rows = page.rows().expect("whole census");
    let mut actual: Vec<_> = rows.iter().map(|row| (row.chip.task, phase(&row.chip).expect("live worker"))).collect();
    actual.sort_unstable_by_key(|&(task, _)| task);
    assert_eq!(
        actual,
        [
            (idle, Phase::Idle),
            (waiting, Phase::Waiting),
            (stuck, Phase::Stuck),
            (paused, Phase::Paused),
            (retrying[0], Phase::Queued),
            (retrying[1], Phase::Queued),
            (running, Phase::Running),
            (closing, Phase::Closing),
        ]
    );
    assert_summary(page.summary().expect("real project summary"), &actual);

    front.finish_cancel();
    account_acts::settle(&mut front, &mut root);
    assert!(front.engine.task(closing).is_none(), "the worker's terminal ends the cancelled task");
}

fn assert_summary(summary: &c::ProjectSummary, rows: &[(u64, Phase)]) {
    let running = summary.names.iter().map(|kind| kind.count).sum();
    for (phase, count) in [
        (Phase::Running, running),
        (Phase::Queued, summary.queued),
        (Phase::Idle, summary.idle),
        (Phase::Waiting, summary.waiting),
        (Phase::Closing, summary.closing),
        (Phase::Paused, summary.paused),
        (Phase::Stuck, summary.stuck),
    ] {
        assert_eq!(count as usize, rows.iter().filter(|&&(_, actual)| actual == phase).count(), "{phase:?}");
    }
}

fn ask(driver: &mut Driver, key: u8, op: Op) -> people::Outcome {
    budget::ask_person(driver, key, people::PartyIntent::one(people::ApplicationScope::Project(PROJECT), op));
    let reply = driver.delivered.iter().rev().find_map(|delivery| match delivery {
        engine::Delivery::WebReply { to, reply } if *to == ReplyTo::new(Token::new(u64::from(key))) => Some(reply),
        _ => None,
    });
    let Some(people::Reply::Outcome(outcome)) = reply else { panic!("owner act {key}: {reply:?}") };
    outcome.clone()
}

fn report(driver: &Driver, words: &[u8]) -> people::Member {
    let intent = walking::as_report(driver.chat_ask(PROJECT, words));
    let Some(Op::Create { batch: Batch::People(batch) }) = intent.ops.into_boxed().into_iter().next() else {
        panic!("report creation fixture")
    };
    let [mut member] = *Box::<[people::Member; 1]>::try_from(batch).expect("one report");
    member.label = 0;
    member.budget = people::Budget::Named;
    member.authority.spend = SPEND;
    member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    member
}

fn create_member(driver: &mut Driver, key: u8, member: people::Member) -> u64 {
    let outcome = ask(driver, key, Op::Create { batch: Batch::People(Box::new([member])) });
    let people::Outcome::Created { first, last, .. } = outcome else { panic!("creation {key}: {outcome:?}") };
    assert_eq!(first, last);
    first
}

fn create(driver: &mut Driver, key: u8, words: &[u8], after: Option<u64>) -> u64 {
    let mut member = report(driver, words);
    if let Some(after) = after {
        member.dependencies = Box::new([people::Dependency::Existing(after)]);
    }
    create_member(driver, key, member)
}

fn stop(driver: &mut Driver, key: u8, task: u64) {
    ask(driver, key, Op::Stop { task, reason: b"Pause here".as_slice().into() });
}

fn attempt(driver: &Driver, task: u64) -> u64 {
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            engine::Delivery::Assigned { assignment, .. } if assignment.task == task => Some(assignment.attempt),
            _ => None,
        })
        .unwrap_or_else(|| panic!("report {task} not assigned: {:?}", driver.task(task).map(|row| &row.phase)))
}

fn parked_chat(driver: &mut Driver, key: u8, words: &[u8]) -> u64 {
    let mut member = report(driver, words);
    member.flags.conversation = true;
    member.flags.ended_by = people::EndedBy::Requester;
    let task = create_member(driver, key, member);
    finish(driver, task, tasks::End::Parked);
    task
}

fn finish(driver: &mut Driver, task: u64, end: tasks::End) {
    driver.answer(WORKER, task, attempt(driver, task), 0, end, engine::Parts::none());
    driver.settle();
}

fn exceed_output_bound(driver: &mut Driver, task: u64) {
    let answer = host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: host::Ending::Failed {
            detail: Box::new([]),
            failure: host::Failure::Run(host::RunFailure::Exceeded(host::Exceeded {
                bound: host::Bound::Output,
                value: 2048,
            })),
            work: host::Work { left: None, saved: None },
            model: None,
        },
    };
    let attempt = Token::new(attempt(driver, task));
    driver.send(protocol::up(
        WORKER,
        host::LinkUp::Answer { run: Token::new(task), attempt, answer },
        engine::Parts::none(),
    ));
    driver.settle();
}

fn person_task(driver: &mut Driver) -> u64 {
    let mut member = report(driver, b"Decide what to do next");
    member.executor = people::TaskExecutor::Person(people::PersonAddress::Role(0));
    member.authority.tools = 0;
    member.authority.grants = Box::new([]);
    member.authority.spend = 0;
    member.parameters = Box::new([people::Parameter::Bytes { name: 1, value: b"yes".as_slice().into() }]);
    member.contract = people::Contract::Verdict {
        choices: Box::new([people::Verdict {
            code: 1,
            words: tasks::REPORT_FLOOR,
            followups: 0,
            fields: Box::new([]),
        }]),
    };
    create_member(driver, 19, member)
}

fn procedure(driver: &mut Driver) -> u64 {
    // A gathering waits for work to be added, without starting an extra worker.
    driver.adopt_way_home(
        24,
        &[
            (b".temper/ways.toml", b"offer = ['milestone']\n"),
            (
                b".temper/ways/milestone.toml",
                br"headline = 'Milestone'
start = 'gathering'
[tasks.gathering]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'scripted' }
contract = 'report'
tracked = true
",
            ),
            (b".temper/charters/scripted.md", b"+++\nsettings = 'scripted'\n+++\nWrite a report.\n"),
        ],
        &[],
    );
    let mut call = starting::call(Some(b"milestone"));
    call.words = b"Gather reports".as_slice().into();
    call.values.budget = Some(tasks::TemplateBudget::Amount(SPEND));
    driver.start_work(25, call)
}

fn joined() -> Joint {
    let mut bounds = front::engine_limits();
    temper_engine_domain_world::fixtures::admit_person_reports(&mut bounds, 1);
    bounds.tasks.tasks = LIVE;
    bounds.tasks.project_tasks = LIVE;
    bounds.tasks.funders = LIVE;
    bounds.people.inbox_tasks = LIVE * 2;
    bounds.people.requests = REQUESTS;
    bounds.fleet.slots = SLOTS;
    bounds.fleet.workstreams = SLOTS;
    bounds.documents.rows = LIVE;
    bounds.tasks.retries.run = tasks::Retry { retries: 1, base: RETRY_DELAY, max: RETRY_DELAY };
    bounds.authority.executors = EXECUTOR_KINDS;
    bounds.tasks.executor_kinds = EXECUTOR_KINDS;
    bounds.documents.executors = EXECUTOR_KINDS;
    let configs = std::array::from_fn(|_| {
        let mut config = walking::config(fixtures::SEED);
        config.core.defaults.workers[0].places = SLOTS;
        fixtures::configure_work_ways(&mut config, &mut bounds);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        for placement in [&mut config.core.defaults.rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority]
        {
            placement.delegation.kinds = Box::new([
                authority::Executor::Charter(1),
                authority::Executor::Procedure(jig_domain_core::GATHERING),
                authority::Executor::Role(0),
            ]);
        }
        config
    });
    let mut front =
        Joint::with_engine(fixtures::SEED, &client_limits(), Store::with_limits(&bounds), configs, &bounds, SLOTS);
    front.engine.sign_in();
    front.engine.settle();
    front
}

fn client_limits() -> client::Limits {
    let mut limits = fixtures::domain_limits();
    limits.client.domain.rows = LIVE;
    limits
}
