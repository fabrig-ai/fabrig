//! Connector asks carry the gathering's first delegate lines (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::engine::{self, Engine, Event, Peer, Request, application, party, store};
use crate::reads::{ApplicationFacts, Position, Read, Reader, Row, Scope, row_key};
use crate::test_access;
use crate::tests::{config, core_with_config, fixtures, inbox_kind, limits, new_row, send_task, stored_row};
use crate::{Record, documents};
use jig_domain_contract::{
    Ask,
    parts::{self, PartAsk, PartsAsk},
};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall};

const PARTY: u64 = 1;
const PROJECT: u32 = 1;
const PERIOD: u64 = 1;
const PARENT: u64 = 1;
const FIRST: u64 = 2;
const SECOND: u64 = 3;
const UNTRACKED: u64 = 4;
const OLDER_END: u64 = 5;
const NEWER_END: u64 = 6;
const GATHERING: tasks::Executor = tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING };
const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
const REPLY: Token = Token::new(13);
const MANY: usize = 20; // More delegates than a gathering part can show.
const BUDGET: u64 = 500; // Enough for all twenty 10-unit child tasks.

fn fixture(executor: tasks::Executor, priorities: &[Option<u32>]) -> (Engine, Env<crate::Limits>) {
    let mut limits = limits();
    let many = u32::try_from(MANY).unwrap();
    limits.tasks.tasks = many.checked_add(1).unwrap(); // One parent and all of its delegates.
    limits.tasks.project_tasks = limits.tasks.tasks;
    limits.tasks.tree_tasks = limits.tasks.tasks;
    limits.tasks.delegates = many;
    limits.tasks.batch = many;
    // A result credit per delegate, and the parent's own.
    limits.tasks.inbox_messages = limits.tasks.tasks;
    limits.tasks.inbox_bytes = limits.tasks.result_bytes.checked_mul(limits.tasks.inbox_messages).unwrap();
    let mut configured = config(41);
    configured.parts = Box::new([inbox_kind(configured.connectors[0])]);
    let mut core = core_with_config(configured, &limits);
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(REPLY), project: PROJECT, period: PERIOD, budget: BUDGET },
    );
    let mut parent = new_row(&core, PARENT, tasks::Funder::Period { project: PROJECT, period: PERIOD }, Some(1));
    parent.executor = executor;
    if executor == GATHERING {
        parent.flags.ended_by = tasks::EndedBy::Requester;
    }
    parent.numbers.budget = BUDGET;
    parent.authority.budget.spend = BUDGET;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(PARTY), Box::new([parent]));
    let mut delegates = List::with_capacity(many);
    for (at, &tracked) in priorities.iter().enumerate() {
        let number = delegate_number(at);
        delegates.push(new_row(&core, number, tasks::Funder::Task(PARENT), tracked)).unwrap();
    }
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: true,
            maker: Some(PARTY),
            places: Box::new([]),
            reply_to: ReplyTo::new(REPLY),
            creator: tasks::Party::Task(PARENT),
            batch: delegates.into_boxed(),
        },
    );
    core.lifecycle.set_opened_for_test(true);
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn delegate_number(at: usize) -> u64 {
    FIRST.checked_add(u64::try_from(at).unwrap()).unwrap()
}

fn request(engine: &mut Engine, env: &Env<crate::Limits>, read: Read) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Party(party::In::Read {
            reader: Reader::Application { reply: ReplyTo::new(REPLY), party: PARTY },
            read,
        }),
        &mut out,
    );
    out
}

fn query(engine: &mut Engine, env: &Env<crate::Limits>) -> Queue<Request> {
    let parent = test_access::core(engine).tasks.task(PARENT).expect("parent task");
    let phase = match &parent.phase {
        tasks::Phase::Waiting => documents::PhaseClass::Waiting,
        tasks::Phase::Active(_) => documents::PhaseClass::Working,
        other @ (tasks::Phase::Closing(_) | tasks::Phase::Held { .. } | tasks::Phase::Ended(_)) => {
            panic!("a live fixture parent: {other:?}");
        }
    };
    let kind = test_access::core(engine).config.part_kinds()[0];
    request(
        engine,
        env,
        Read::Tasks {
            query: documents::TaskQuery {
                project: Some(PROJECT),
                requester: Some(tasks::Party::Person(PARTY)),
                root: None,
                parent: None,
                label: None,
                phase: Some(phase),
                executor: None,
                tracked: None,
                order: documents::QueryOrder::Number,
                parts: List::from_boxed(Box::new([PartAsk { owner: kind.owner, kind: kind.kind, version: 1 }])),
            },
            live: None,
            ended: None,
        },
    )
}

fn cancel(engine: &mut Engine, env: &Env<crate::Limits>, number: u64, wall: Wall) -> tasks::TaskRecord {
    let mut out = Queue::uncapped();
    let task_env = Env { wall, ..env.with(env.limits.tasks) };
    for event in [
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(REPLY),
            by: tasks::Party::Task(PARENT),
            operation: tasks::Cancel { task: number, reason: Box::new([]), grace: None, message: None },
        },
        tasks::Event::EffectsSettled { task: number },
        tasks::Event::Settled { task: number },
    ] {
        tasks::step(&mut engine.core.tasks, &task_env, event, &mut out);
    }
    while let Some(request) = out.pop() {
        if let tasks::Request::Save { record: tasks::Stored::Ended(row) } = request {
            return *row;
        }
    }
    panic!("delegate {number} ended");
}

fn ended_edge(number: u64, owner: Option<tasks::TaskRecord>) -> Row {
    stored_row(Record::Tasks(tasks::Stored::EndedDelegate(tasks::Edge { requester: PARENT, task: number })), owner)
}

fn load_page(
    engine: &mut Engine,
    env: &Env<crate::Limits>,
    mut out: Queue<Request>,
    row: Row,
    next: Option<Position>,
) -> Queue<Request> {
    let request = out.pop();
    let Some(Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Read(range) }))) = request else {
        panic!("a delegate history load: {request:?}")
    };
    assert_eq!(range.scope, Scope::EndedDelegates { task: PARENT });
    engine::step(
        engine,
        env,
        Event::Store(store::In::Loaded {
            load,
            result: store::Answer::Rows(store::Rows::Read { rows: Box::new([row]), next }),
        }),
        &mut out,
    );
    out
}

fn ask(mut out: Queue<Request>) -> (jig_domain_contract::Connector, PartsAsk) {
    let Some(Request::Ask(connector, Ask::Parts(parts::Ask::Lines(ask)))) = out.pop() else {
        panic!("a parts ask: {out:?}")
    };
    (connector, ask)
}

fn row_facts(ask: &PartsAsk) -> &parts::TaskFacts {
    let [facts] = ask.facts.as_slice() else { panic!("one parent row") };
    facts
}

fn live_line(engine: &Engine, env: &Env<crate::Limits>, number: u64) -> parts::TaskLine {
    let row = test_access::core(engine).tasks.task(number).expect("live delegate");
    documents::task_line(test_access::core(engine), &env.limits, PARTY, row, None).expect("party's line")
}

#[test]
fn gathering_parts_keep_ordered_live_retained_and_summary_lines() {
    let (mut engine, env) = fixture(GATHERING, &[Some(2), Some(1), None, None, None]);
    let older = cancel(&mut engine, &env, OLDER_END, Wall::from_nanos(10));
    let newer = cancel(&mut engine, &env, NEWER_END, Wall::from_nanos(20));
    let summary = tasks::TaskSummary::of(&newer);
    let mut first_page = ended_edge(OLDER_END, Some(older.clone()));
    first_page.ended_read = Some(0);
    let next = row_key(&first_page);
    let mut second_page = ended_edge(NEWER_END, None);
    second_page.summary = Some(Box::new(summary.clone()));
    let expected = [
        live_line(&engine, &env, SECOND),
        live_line(&engine, &env, FIRST),
        live_line(&engine, &env, UNTRACKED),
        documents::task_line_from_summary(test_access::core(&engine), &env.limits, PARTY, &summary).unwrap(),
        documents::task_line(test_access::core(&engine), &env.limits, PARTY, &older, first_page.ended_read).unwrap(),
    ];
    let out = query(&mut engine, &env);
    let out = load_page(&mut engine, &env, out, first_page, next);
    let (_, ask) = ask(load_page(&mut engine, &env, out, second_page, None));
    let facts = row_facts(&ask);
    assert_eq!(facts.delegate_lines.as_slice(), &expected);
    let numbers = [SECOND, FIRST, UNTRACKED, NEWER_END, OLDER_END];
    assert_eq!(facts.delegates.as_slice().len(), numbers.len());
    for (child, number) in facts.delegates.iter().zip(numbers) {
        assert_eq!(child.number, number);
    }
}

#[test]
fn gathering_parts_keep_only_the_first_sixteen_delegate_lines() {
    const SHOWN: usize = 16; // The milestone card's preview, not the delegate count.
    let (mut engine, env) = fixture(GATHERING, &[None; MANY]);
    let (_, ask) = ask(query(&mut engine, &env));
    let facts = row_facts(&ask);
    assert_eq!(facts.delegates.as_slice().len(), MANY);
    assert_eq!(facts.delegate_lines.as_slice().len(), SHOWN);
    for (at, line) in facts.delegate_lines.iter().enumerate() {
        assert_eq!(*line, live_line(&engine, &env, delegate_number(at)));
    }
}

#[test]
fn non_gathering_parts_carry_no_delegate_lines() {
    let (mut engine, env) = fixture(AGENT, &[None]);
    let (_, ask) = ask(query(&mut engine, &env));
    let facts = row_facts(&ask);
    assert!(!facts.delegates.is_empty());
    assert!(facts.delegate_lines.is_empty());
}

#[test]
fn application_task_reads_do_not_carry_delegate_lines() {
    let (mut engine, env) = fixture(GATHERING, &[None]);
    let mut out = request(&mut engine, &env, Read::Task { task: PARENT });
    let Some(Request::Held(Peer::Application(application::Out::Read { facts: Some(facts), .. }))) = out.pop() else {
        panic!("held task facts")
    };
    let ApplicationFacts::Task(task) = *facts else { panic!("point task facts") };
    assert!(!task.delegates.is_empty());
    assert!(task.delegate_lines.is_empty());

    let (connector, ask) = ask(query(&mut engine, &env));
    let mut parts = List::with_capacity(1);
    parts.push(parts::MadePart::Nothing).unwrap();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(connector, jig_domain_contract::Up::Parts(parts::Up::Lines { token: ask.token, parts })),
        &mut out,
    );
    let Some(Request::Held(Peer::Application(application::Out::Read { facts: Some(facts), .. }))) = out.pop() else {
        panic!("held task page facts")
    };
    let ApplicationFacts::Tasks(page) = *facts else { panic!("page task facts") };
    let [task] = page.as_slice() else { panic!("one visible parent") };
    assert!(task.delegate_lines.is_empty());
}
