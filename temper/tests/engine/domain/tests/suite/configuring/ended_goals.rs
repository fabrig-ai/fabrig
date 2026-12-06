//! Ended goals across the store, Ask temper and ctl (temper/docs/design/domain/agent/see-pages.md, 5).
use super::{ASK_CHARTER, ASK_TEMPLATE, CHANNEL, CHAT_TEMPLATE, GOAL_TEMPLATE, PROJECT};
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op},
    requests::ApplicationScope,
};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use serde_json::json;
use skein_lib::{Duration, ReplyTo, Token, Wall};
use temper_engine_domain::{self as engine, Event, Key, PartyInput, Record};
use temper_engine_domain_world::{
    forge_routes::{World, box_limits},
    host_tool::forge_host_tool,
    protocol, starting, tier_task_show,
};

fn act(world: &mut World, key: u8, op: Op) -> people::Outcome {
    let before = world.web_replies.len();
    world.send(Event::Party(PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner"),
                key: [key; 16],
            },
            ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.oracle_settle();
    let [people::Reply::Outcome(outcome)] = &world.web_replies[before..] else {
        panic!("expected one outcome: {:?}", &world.web_replies[before..]);
    };
    outcome.clone()
}

// A listed task can end through the person entrance without a way, a worker, or a forge resource.
pub(super) fn listed_task(mut intent: people::PartyIntent, label: u32, tracked: Option<u32>) -> people::PartyIntent {
    let Some(Op::Create { batch: Batch::People(batch) }) = intent.ops.get_mut(0) else { panic!("one task") };
    let row = &mut batch[0];
    row.executor = people::TaskExecutor::Person(people::PersonAddress::Role(0));
    row.contract = people::Contract::Report { words: tasks::REPORT_FLOOR };
    row.flags = people::Flags { listed: true, ..people::Flags::PLAIN };
    row.label = label;
    row.tracked = tracked;
    row.budget = people::Budget::Named;
    row.authority.spend = 0;
    row.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    intent
}

pub(super) fn cancel(task: u64) -> Op {
    Op::Cancel { task, reason: b"Work is over".as_slice().into(), grace: None }
}

fn create(world: &mut World, key: u8, intent: people::PartyIntent) -> u64 {
    let op = intent.ops.into_boxed().into_iter().next().expect("one create");
    let outcome = act(world, key, op);
    let people::Outcome::Created { first, .. } = outcome else { panic!("create: {outcome:?}") };
    first
}

fn end_task(world: &mut World, key: u8, label: u32, tracked: Option<u32>, title: &[u8]) -> (u64, Wall) {
    let intent = listed_task(world.chat(PROJECT, title), label, tracked);
    let task = create(world, key, intent);
    assert_eq!(act(world, key + 1, cancel(task)), people::Outcome::Cancelled { task });
    let key = Key::Core(core::Key::Tasks(tasks::Key::Ended(task)));
    let Some(Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key) else {
        panic!("T{task} ended through the engine");
    };
    assert_eq!((row.project, row.label, row.tracked, row.flags.listed), (PROJECT, label, tracked, true));
    (task, row.ended_at.expect("ended at"))
}

fn asking_chat(world: &mut World, template: &core::Template) -> engine::Assignment {
    let mut hello = protocol::hello_slots(CHANNEL, 1, Box::new([]));
    let Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: bounds, .. }, .. }) = &mut hello
    else {
        panic!("worker hello")
    };
    bounds.bounds.turns = 800;
    bounds.bounds.time = Duration::from_secs(28_800);
    bounds.bounds.message_bytes = world.env.limits.tasks.message_bytes.max(world.env.limits.tasks.result_bytes);
    bounds.bounds.inbox = world.env.limits.tasks.run_inbox;
    world.send(hello);
    let mut intent = world.chat(PROJECT, b"Which goals have ended?");
    let Some(Op::Create { batch: Batch::People(batch) }) = intent.ops.get_mut(0) else { panic!("chat") };
    let people::TemplateExecutor::Charter(charter) = template.executor else { panic!("Ask temper's charter") };
    batch[0].executor = people::TaskExecutor::Agent { charter };
    batch[0].label = template.label;
    batch[0].flags.ended_by = people::EndedBy::Requester;
    let task = create(world, 20, intent);
    let run = starting::assigned(world, task);
    assert_eq!(run.charter, ASK_CHARTER);
    run
}

fn assert_see_pages(world: &mut World, run: &engine::Assignment, goals: &[u64], page_rows: usize) {
    let mut address = "goals ended".to_owned();
    for (page, expected) in goals.chunks(page_rows).enumerate() {
        let (body, error) = forge_host_tool(
            world,
            run,
            u32::try_from(page + 1).expect("page number"),
            b"see",
            json!({"address": address}).to_string().as_bytes(),
        );
        let text = std::str::from_utf8(&body).expect("UTF-8 see reply");
        assert!(!error, "{address}: {text}");
        let mut lines = text.lines();
        assert!(lines.next().expect("heading").starts_with("ended goals of "), "{text}");
        for task in expected {
            assert!(
                lines.next().is_some_and(|line| line.starts_with(&format!("goal {task}, "))),
                "expected T{task}: {text}"
            );
        }
        let tail = lines.next().expect("continuation or end");
        if page == 0 {
            let token = tail.strip_prefix("more: ").unwrap_or_else(|| panic!("no ended-goals continuation: {text}"));
            address = format!("more {token}");
        } else {
            assert_eq!(tail, "the list ends here.", "{text}");
        }
        assert_eq!(lines.next(), Some("see: task N · goals"), "{text}");
        assert_eq!(lines.next(), None, "{text}");
    }
}

fn assert_ctl_pages(world: &mut World, goals: &[u64], page_rows: usize) {
    let mut command = format!("task list --project {PROJECT} --tracked --ended");
    for (page, expected) in goals.chunks(page_rows).enumerate() {
        let args: Vec<_> = command.split_ascii_whitespace().map(str::as_bytes).collect();
        let printed = tier_task_show::print(world, &args, false);
        assert_eq!(printed.status, 0, "{command}: {}", String::from_utf8_lossy(&printed.stderr));
        let text = std::str::from_utf8(&printed.stdout).expect("UTF-8 ctl output");
        let mut lines = text.lines();
        for task in expected {
            assert!(
                lines.next().is_some_and(|line| line.starts_with(&format!("{task} · "))),
                "expected T{task}: {text}"
            );
        }
        let tail = lines.next().expect("continuation or end");
        if page == 0 {
            tail.strip_prefix("read on with: ")
                .unwrap_or_else(|| panic!("no ctl continuation: {text}"))
                .clone_into(&mut command);
        } else {
            assert_eq!(tail, "no more", "{text}");
        }
        assert_eq!(lines.next(), None, "{text}");
    }
}

#[test]
fn ended_goals_start_on_the_first_page_in_see_and_ctl() {
    let mut bounds = box_limits();
    bounds.documents.rows = 2;
    let defaults = super::config().core.defaults;
    let model = &defaults.models[0].model;
    let template = |number| defaults.templates.iter().find(|row| row.number == number).expect("stock template");
    let goal = template(GOAL_TEMPLATE);
    let chat = template(CHAT_TEMPLATE);
    let mut world = World::configured_stock_limits(&defaults, model, &bounds);
    world.sign_in();
    let rows = world.env.limits.documents.rows;
    let joins = world.store.read_joins();
    assert!(rows <= joins, "a page can join all its rows");

    let mut key = 40;
    let mut last_end = Wall::EPOCH;
    let mut goals = Vec::new();
    for n in 0..=rows {
        let (task, ended) = end_task(&mut world, key, goal.label, goal.tracked, format!("Goal {n}").as_bytes());
        assert!(ended > last_end, "goal endings occur at distinct times");
        last_end = ended;
        goals.push(task);
        key += 2;
    }
    goals.reverse();
    // The listed index puts the chat label first, then the goal label, newest first within each.
    // Both sets of untracked tasks are in front of the tracked goals on that index.
    assert!(chat.label < goal.label);
    for n in 0..=joins {
        let label = if n % 2 == 0 { goal.label } else { chat.label };
        let (_, ended) = end_task(&mut world, key, label, None, format!("Untracked {n}").as_bytes());
        assert!(ended > last_end, "untracked tasks end after the goals");
        key += 2;
    }

    let run = asking_chat(&mut world, template(ASK_TEMPLATE));
    world.oracle_settle();
    let before = world.store.rows.clone();
    let commits = world.store.applied;
    let page_rows = usize::try_from(rows).expect("page rows fit");
    assert_see_pages(&mut world, &run, &goals, page_rows);
    assert_eq!(world.store.rows, before, "see leaves the rows unchanged");
    assert_eq!(world.store.applied, commits, "see commits nothing");
    assert_ctl_pages(&mut world, &goals, page_rows);
    assert_eq!(world.store.rows, before, "ctl leaves the rows unchanged");
    assert_eq!(world.store.applied, commits, "ctl commits nothing");
    world.close();
}
