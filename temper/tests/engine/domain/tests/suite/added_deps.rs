//! Adversarial dependency amendments through the engine's public world.
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Queue, ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::journal_limits as journal;
use temper_engine_domain_world::{direct::Driver, fixtures, protocol, store::Store, walking};

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const PARENT_CHAT: u8 = 31;
// Chat plus up to four siblings; two pending dependencies exercise both sides of the bound.
const TASKS: u32 = 6;
const DEPENDENCIES: u32 = 2;
const DELEGATE_CALL: u64 = 10;
const AMEND_CALL: u64 = 20;
const FOLLOWUP_CALL: u64 = 21;
// One initial assignment before the final wait lifts.
const INITIAL_RUNS: usize = 1;
const REPORT: &[u8] = b"report before release";

pub(super) fn limits() -> engine::Limits {
    let mut bounds = walking::limits();
    bounds.tasks.tasks = TASKS;
    bounds.tasks.project_tasks = TASKS;
    bounds.tasks.tree_tasks = TASKS;
    bounds.tasks.depth = 2;
    bounds.tasks.delegates = 4;
    bounds.tasks.references = TASKS;
    bounds.tasks.batch = 3;
    bounds.tasks.dependencies = DEPENDENCIES;
    bounds.tasks.inbox_messages = 8;
    bounds.tasks.inbox_bytes = 512;
    bounds.people.inbox_tasks = TASKS * 2;
    bounds.people.inbox_recipients = TASKS * 4 + 1;
    bounds.authority.batch = 3;
    bounds.fleet.attempts = TASKS + 1;
    bounds.fleet.slots = TASKS - 1;
    bounds.call_records = 8;
    bounds.brief.sections = 5;
    bounds.journal.writes = journal::TREE_WRITES;
    bounds.journal.held = 300;
    bounds.journal.deliveries = 100;
    bounds.watermark = engine::default_watermark(&bounds.journal);
    bounds
}

pub(super) fn configuration() -> engine::Config {
    let mut config = walking::config(92);
    config.core.defaults.charters[0].policy.model.price_unit = 2000;
    config.core.settings.models[0] = config.core.defaults.charters[0].policy.model.clone();
    let mut rules = config.core.defaults.rules.clone();
    rules.maximum_run_spend = 5;
    rules.ceiling.delegation.tasks = TASKS;
    rules.ceiling.delegation.depth = 3;
    let mut policy = config.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.delegation.tasks = TASKS;
    policy.ceiling.delegation.depth = 3;
    policy.roles[0].authority.delegation.tasks = TASKS;
    policy.roles[0].authority.delegation.depth = 3;
    policy.roles[0].authority.budget.spend = 150;
    policy.roles[0].period_spend = 500;
    let mut authority = jig_domain_authority::Domain::new(rules, limits().authority).expect("fixture authority");
    let mut out = Queue::uncapped();
    jig_domain_authority::step(&mut authority, jig_domain_authority::Event::Policy { project: 1, policy }, &mut out);
    config.core.seed_projects[0].policy.policy = authority.policy(1).expect("configured seed policy").clone();
    config.core.defaults.rules = authority.rules().clone();
    config
}

fn story() -> (Driver, engine::Assignment) {
    story_with([configuration(), configuration()], &limits())
}

fn story_with(configs: [engine::Config; 2], bounds: &engine::Limits) -> (Driver, engine::Assignment) {
    let mut driver = Driver::configured(Store::new(), configs, bounds);
    driver.send(protocol::hello_slots(CHANNEL, bounds.fleet.slots, Box::new([])));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let session = driver.session();
    let parent = ask_chat(&mut driver, session, PROJECT, PARENT_CHAT, b"amend my live delegates");
    let parent = assignment(&driver, parent);
    (driver, parent)
}

fn ask_chat(driver: &mut Driver, sign_in: u64, project: u32, key: u8, words: &[u8]) -> u64 {
    let reply = Token::new(u64::from(key));
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = driver.chat_ask(project, words);
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(reply), sign_in, key: [key; 16] },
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
    let reply = web_reply(driver, reply);
    let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = reply else {
        panic!("chat created in project {project}: {reply:?}");
    };
    *first
}

fn web_reply(driver: &Driver, token: Token) -> Option<&people::Reply> {
    driver.delivered.iter().find_map(|delivery| match delivery {
        engine::Delivery::WebReply { to, reply } if *to == ReplyTo::new(token) => Some(reply),
        _ => None,
    })
}

fn siblings(driver: &mut Driver, parent: &engine::Assignment, names: &[&[u8]]) -> Vec<u64> {
    const BATCH: usize = 3; // the configured task and authority batch bounds.
    let mut tasks = Vec::new();
    for (index, names) in names.chunks(BATCH).enumerate() {
        let call = DELEGATE_CALL + u64::try_from(index).expect("small batch count");
        fixtures::tool_call(
            driver,
            parent,
            call,
            engine::Tool::Delegate {
                batch: names.iter().map(|name| fixtures::report_delegate(name, Box::new([]))).collect(),
            },
        );
        let Some(engine::CallAnswer::Delegated(children)) = driver.answered(call) else {
            panic!("delegate fixture: {:?}", driver.answered(call));
        };
        tasks.extend(children.iter().map(|child| child.task));
    }
    tasks
}

pub(super) fn assignment(driver: &Driver, task: u64) -> engine::Assignment {
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let engine::Delivery::Assigned { assignment, .. } = delivery {
                (assignment.task == task).then(|| assignment.as_ref().clone())
            } else {
                None
            }
        })
        .expect("delegate's live run")
}

fn amend(driver: &mut Driver, parent: &engine::Assignment, call: u64, target: u64, revision: u64, deps: &[u64]) {
    let mut amendment = fixtures::task_amendment(None, None, b"wait for prerequisites");
    amendment.dependencies = Some(deps.into());
    fixtures::tool_call(
        driver,
        parent,
        call,
        engine::Tool::Amend { keep_parameters: false, target, revision, amendment },
    );
}

fn finish(driver: &mut Driver, run: &engine::Assignment) {
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
}

fn starts(driver: &Driver, task: u64) -> usize {
    driver
        .delivered
        .iter()
        .filter(|delivery| {
            matches!(delivery,
        engine::Delivery::Assigned { assignment, .. } if assignment.task == task)
        })
        .count()
}

fn kept_story() -> (Driver, engine::Assignment, u64, u64) {
    let (mut driver, parent) = story();
    let (report, prerequisite) = keep_report(&mut driver, &parent);
    (driver, parent, report, prerequisite)
}

fn keep_report(driver: &mut Driver, parent: &engine::Assignment) -> (u64, u64) {
    let children = siblings(driver, parent, &[b"report", b"prerequisite"]);
    let [report, prerequisite] = children.as_slice() else { panic!("two delegates") };
    amend(driver, parent, AMEND_CALL, *report, 0, &[*prerequisite]);
    (*report, *prerequisite)
}

fn finish_task(driver: &mut Driver, task: u64) {
    let run = assignment(driver, task);
    finish(driver, &run);
}

#[test]
fn restarting_a_parked_kept_task_does_not_start_it() {
    // jig's domain/tasks/lifecycle-endings.md, 1, and domain/tasks/holds.md, 7: restoration preserves the pending keep.
    let (mut driver, parent, report, prerequisite) = kept_story();
    finish_task(&mut driver, report);
    let prerequisite_run = assignment(&driver, prerequisite);
    let mut restored = Driver::cold(driver.store.fork(), configuration(), &limits());
    restored.events.push_back(protocol::hello_slots(
        CHANNEL,
        limits().fleet.slots,
        Box::new([
            protocol::hosting(parent.task, parent.attempt, jig_domain_link::Phase::Active),
            protocol::hosting(prerequisite_run.task, prerequisite_run.attempt, jig_domain_link::Phase::Active),
        ]),
    ));
    restored.settle();
    assert_eq!(starts(&restored, report), 0, "restart must not claim a kept delegate");
    amend(&mut restored, &parent, FOLLOWUP_CALL, report, 1, &[]);
    assert_eq!(starts(&restored, report), INITIAL_RUNS, "removing its last restored dependency wakes it");
}

#[test]
fn a_live_run_hears_the_amendment_that_keeps_it() {
    // jig's domain/tasks/lifecycle-endings.md, 1 and domain/tasks/changes.md: a run already live hears the amendment as it arrives.
    let (driver, _, report, _) = kept_story();
    let run = assignment(&driver, report);
    let messages: Vec<_> = driver
        .delivered
        .iter()
        .filter_map(|delivery| {
            if let engine::Delivery::Link {
                down: jig_domain_host::LinkDown::Message { run: task, attempt, words, .. },
                ..
            } = delivery
            {
                (*task == Token::new(report) && *attempt == Token::new(run.attempt)).then_some(words.as_ref())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        messages,
        vec![b"wait for prerequisites".as_slice()],
        "the current live run must receive the keeping amendment once"
    );
    assert_eq!(starts(&driver, report), INITIAL_RUNS, "keeping a live run must not replace it");
}

fn met_notices(run: &engine::Assignment) -> Vec<(u64, bool)> {
    run.messages
        .iter()
        .filter_map(|word| {
            if let tasks::MessageKind::Met { dependency, removed } = word.kind {
                Some((dependency, removed))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn final_dependency_met_is_in_the_resumed_runs_start() {
    // jig's domain/tasks/lifecycle-endings.md, 1, domain/tasks/messages.md, 1: completion wakes once, carrying the Met notice.
    let (mut driver, _, report, prerequisite) = kept_story();
    finish_task(&mut driver, report);
    finish_task(&mut driver, prerequisite);
    let resumed = assignment(&driver, report);
    let met: Vec<_> = met_notices(&resumed);
    assert_eq!(met, vec![(prerequisite, false)], "Met must be available when the resumed run starts");
}

#[test]
fn removing_the_last_dependency_emits_a_removed_met() {
    // jig's domain/tasks/changes.md and domain/tasks/messages.md, 1: removal wakes with a notice as completion does.
    let (mut driver, parent, report, prerequisite) = kept_story();
    finish_task(&mut driver, report);
    amend(&mut driver, &parent, FOLLOWUP_CALL, report, 1, &[]);
    let resumed = assignment(&driver, report);
    let met: Vec<_> = met_notices(&resumed);
    assert_eq!(met, vec![(prerequisite, true)], "the resumed start must distinguish removal from completion");
}

#[test]
fn parking_a_kept_done_run_spends_no_failure_try() {
    // jig's domain/tasks/lifecycle-endings.md 1; jig/docs/design/domain/engine/executors.md 4: a done run parked while kept spends no try.
    let (mut driver, _, report, _) = kept_story();
    let before = driver.task(report).expect("live report").tries();
    finish_task(&mut driver, report);
    assert_eq!(
        driver.task(report).expect("kept report").tries(),
        before,
        "parking for dependencies must leave every failure counter unchanged"
    );
}

#[test]
fn a_turn_committed_while_kept_resumes_in_the_transcript() {
    // jig's domain/tasks/lifecycle-endings.md 1; jig/docs/design/domain/engine/executors-transcripts.md, 1, jig/docs/design/domain/engine/executors.md, 4: the current turn and saved state survive parking.
    const TURN: &[u8] = b"work finished while kept";
    const FIRST_TURN: u32 = 1;
    let (mut driver, _, report, prerequisite) = kept_story();
    let run = assignment(&driver, report);
    let read = driver.task(report).expect("live report").inbox.last().map(|word| word.number);
    driver.send(protocol::turn(CHANNEL, report, run.attempt, FIRST_TURN, 0, read, TURN));
    driver.settle();
    let mut event = driver.protocol.answer(
        CHANNEL,
        report,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: jig_domain_host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("the world's answer is a worker link")
    };
    answer.turns = FIRST_TURN;
    driver.send(event);
    driver.settle();
    finish_task(&mut driver, prerequisite);
    let resumed = assignment(&driver, report);
    assert!(
        resumed.transcript.iter().any(|turn| turn.as_ref() == TURN),
        "the resumed run must receive the turn committed while kept: {:?}",
        resumed.transcript
    );
}

#[test]
fn only_the_final_pending_dependency_produces_met() {
    // jig's domain/tasks/messages.md 1: the notice is for the last pending dependency.
    let (mut driver, parent) = story();
    let children = siblings(&mut driver, &parent, &[b"report", b"first", b"last"]);
    let [report, first, last] = children.as_slice() else { panic!("three delegates") };
    amend(&mut driver, &parent, AMEND_CALL, *report, 0, &[*first, *last]);
    finish_task(&mut driver, *report);
    finish_task(&mut driver, *first);
    finish_task(&mut driver, *last);
    let resumed = assignment(&driver, *report);
    let notices: Vec<_> = met_notices(&resumed);
    assert_eq!(notices, vec![(*last, false)], "an earlier completion must not produce a premature Met");
}
