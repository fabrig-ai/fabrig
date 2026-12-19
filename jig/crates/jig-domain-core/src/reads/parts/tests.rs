//! Connector asks carry related task facts and delegate lines.

use crate::engine::{self, Engine, Event, Peer, Request, application, party, store};
use crate::reads::{ApplicationFacts, Position, Read, Reader, Row, Scope, row_key};
use crate::test_access;
use crate::tests::{config, core_with_config, fixtures, inbox_kind, limits, new_row, send_task, stored_row};
use crate::{Record, documents};
use jig_domain_contract::{
    Ask,
    parts::{self, Descendant, HoldDecision, PartAsk, PartsAsk},
};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall};

mod live_goals;

const PARTY: u64 = 1;
const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const PERIOD: u64 = 1;
const PARENT: u64 = 1;
const FIRST: u64 = 2;
const SECOND: u64 = 3;
const UNTRACKED: u64 = 4;
const OLDER_END: u64 = 5;
const NEWER_END: u64 = 6;
const OTHER_HOLDER: u64 = 7;
const ABSENT_HOLDER: u64 = 8;
const UNCERTAIN: tasks::Hold = tasks::Hold::Uncertain { entry: 1 };
const GATHERING: tasks::Executor = tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING };
const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
const REPLY: Token = Token::new(13);
const MANY: usize = 20; // More delegates than a gathering part can show.
const BUDGET: u64 = 500; // Enough for all twenty 10-unit child tasks.
const ONE_WATCH_ROW: u32 = 1; // Each watch selects one row.

fn fixture(executor: tasks::Executor, priorities: &[Option<u32>]) -> (Engine, Env<crate::Limits>) {
    fixture_reading(executor, priorities, false)
}

fn fixture_reading(
    executor: tasks::Executor,
    priorities: &[Option<u32>],
    records: bool,
) -> (Engine, Env<crate::Limits>) {
    let (mut engine, env) =
        with_parent_reading(executor, jig_domain_contract::settings::Budgets::On, limits(), records);
    let mut delegates = List::with_capacity(env.limits.tasks.delegates);
    for (at, &tracked) in priorities.iter().enumerate() {
        let number = delegate_number(at);
        delegates.push(new_row(&engine.core, number, tasks::Funder::Task(PARENT), tracked)).unwrap();
    }
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::Make {
            reads_project: true,
            maker: Some(PARTY),
            places: Box::new([]),
            reply_to: ReplyTo::new(REPLY),
            creator: tasks::Party::Task(PARENT),
            batch: delegates.into_boxed(),
        },
    );
    (engine, env)
}

fn with_parent(
    executor: tasks::Executor,
    budgets: jig_domain_contract::settings::Budgets,
    limits: crate::Limits,
) -> (Engine, Env<crate::Limits>) {
    with_parent_reading(executor, budgets, limits, false)
}

/// The same parent, its part kind reading its connector's records or not.
fn with_parent_reading(
    executor: tasks::Executor,
    budgets: jig_domain_contract::settings::Budgets,
    mut limits: crate::Limits,
    records: bool,
) -> (Engine, Env<crate::Limits>) {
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
    let mut kind = inbox_kind(configured.connectors[0]);
    kind.inputs.records = records;
    configured.parts = Box::new([kind]);
    configured.budgets = budgets;
    let mut core = core_with_config(configured, &limits);
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    open_period(&mut core, &limits, PROJECT);
    let mut parent = new_row(&core, PARENT, tasks::Funder::Period { project: PROJECT, period: PERIOD }, Some(1));
    parent.executor = executor;
    if executor == GATHERING {
        parent.flags.ended_by = tasks::EndedBy::Requester;
    }
    parent.numbers.budget = BUDGET;
    parent.authority.budget.spend = BUDGET;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(PARTY), Box::new([parent]));
    core.lifecycle.set_opened_for_test(true);
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn open_period(core: &mut crate::Core, limits: &crate::Limits, project: u32) {
    send_task(
        core,
        limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(REPLY), project, period: PERIOD, budget: BUDGET },
    );
}

fn delegate_number(at: usize) -> u64 {
    FIRST.checked_add(u64::try_from(at).unwrap()).unwrap()
}

fn party_step(engine: &mut Engine, env: &Env<crate::Limits>, input: party::In) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Party(input), &mut out);
    out
}

fn request(engine: &mut Engine, env: &Env<crate::Limits>, read: Read) -> Queue<Request> {
    party_step(
        engine,
        env,
        party::In::Read { reader: Reader::Application { reply: ReplyTo::new(REPLY), party: PARTY }, read },
    )
}

fn parent_query(engine: &Engine) -> documents::TaskQuery {
    let parent = test_access::core(engine).tasks.task(PARENT).expect("parent task");
    let phase = match &parent.phase {
        tasks::Phase::Waiting => documents::PhaseClass::Waiting,
        tasks::Phase::Active(_) => documents::PhaseClass::Working,
        other @ (tasks::Phase::Closing(_) | tasks::Phase::Held { .. } | tasks::Phase::Ended(_)) => {
            panic!("a live fixture parent: {other:?}");
        }
    };
    let kind = test_access::core(engine).config.part_kinds()[0];
    documents::TaskQuery {
        project: Some(PROJECT),
        requester: Some(tasks::Party::Person(PARTY)),
        root: None,
        parent: None,
        label: None,
        phase: Some(phase),
        executor: None,
        tracked: None,
        work_roots: false,
        order: documents::QueryOrder::Number,
        parts: List::from_boxed(Box::new([PartAsk { owner: kind.owner, kind: kind.kind, version: 1 }])),
    }
}

fn query(engine: &mut Engine, env: &Env<crate::Limits>) -> Queue<Request> {
    request(engine, env, Read::Tasks { query: parent_query(engine), live: None, ended: None })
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
    let request = out.pop();
    let Some(Request::Ask(connector, Ask::Parts(parts::Ask::Lines(ask)))) = request else {
        panic!("expected a parts ask, got {request:?} with {out:?} remaining")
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

fn hold_first(engine: &mut Engine, env: &Env<crate::Limits>) -> u64 {
    send_task(&mut engine.core, &env.limits, tasks::Event::HoldTask { task: FIRST, why: UNCERTAIN });
    engine.core.tasks.task(FIRST).unwrap().revisions.hold
}

fn route_first(revision: u64, holder: tasks::EscalationHolder, entry: u64) -> tasks::Event {
    tasks::Event::RoutedEscalation { task: FIRST, revision, holder, entry }
}

#[test]
fn descendant_facts_report_only_the_current_hold_decision() {
    let (mut engine, env) = fixture(AGENT, &[None, None]);
    // Even an injected route to a live task may not expose it across projects.
    open_period(&mut engine.core, &env.limits, OTHER_PROJECT);
    let funder = tasks::Funder::Period { project: OTHER_PROJECT, period: PERIOD };
    let mut other = new_row(&engine.core, OTHER_HOLDER, funder, None);
    other.project = OTHER_PROJECT;
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(PARTY), Box::new([other]));
    engine.core.tasks.task(OTHER_HOLDER).expect("a live holder in the other project");
    let revision = hold_first(&mut engine, &env);
    let held = Some(parts::TaskHold { why: UNCERTAIN, since: env.wall });
    let assert_facts = |engine: &Engine, decision| {
        let parent = engine.core.tasks.task(PARENT).unwrap();
        let facts = super::facts::task(&engine.core, &env.limits, parent);
        let [first, second] = facts.descendants.as_slice() else { panic!("two live descendants") };
        assert_eq!((first.task, first.hold, first.decision), (FIRST, held, decision));
        assert_eq!((second.task, second.hold, second.decision), (SECOND, None, None));
    };
    assert_eq!(engine.core.tasks.task(FIRST).unwrap().escalation, tasks::Escalation::Routing { revision });
    assert_facts(&engine, None);
    for (holder, decision, entry) in [
        (tasks::EscalationHolder::Task(PARENT), HoldDecision::Task(PARENT), 1),
        (tasks::EscalationHolder::Task(OTHER_HOLDER), HoldDecision::OutsideProject, 2),
        (tasks::EscalationHolder::Task(ABSENT_HOLDER), HoldDecision::OutsideProject, 3),
        (tasks::EscalationHolder::Person(PARTY), HoldDecision::OutsideProject, 4),
        (tasks::EscalationHolder::Role { project: PROJECT, role: 1 }, HoldDecision::OutsideProject, 5),
    ] {
        send_task(&mut engine.core, &env.limits, route_first(revision, holder, entry));
        assert_facts(&engine, Some(decision));
    }
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::DecideEscalation {
            reply_to: ReplyTo::new(REPLY),
            task: FIRST,
            revision,
            by: tasks::EscalationDecider::Person(PARTY),
            entry: None,
            decision: tasks::EscalationDecision::Reject { reason: Box::from(&b"leave held"[..]) },
        },
    );
    assert_facts(&engine, Some(HoldDecision::Rejected));
}

fn sign_in(engine: &mut Engine, env: &Env<crate::Limits>) -> u64 {
    let identity = engine.core.people.identity(PARTY).unwrap().clone();
    let out =
        party_step(engine, env, party::In::SignIn { until: None, held: None, reply_to: ReplyTo::new(REPLY), identity });
    for request in &out {
        if let Request::Held(Peer::Party(party::Out::Reply {
            reply: jig_domain_people::Reply::SignedIn { sign_in, .. },
            ..
        })) = request
        {
            return *sign_in;
        }
    }
    panic!("a sign-in: {out:?}");
}

fn watch_query(
    engine: &mut Engine,
    env: &Env<crate::Limits>,
    query: documents::TaskQuery,
    watcher: Token,
) -> (jig_domain_contract::Connector, PartsAsk) {
    let sign_in = sign_in(engine, env);
    // Settle the fixture's initial goal projection before watching.
    engine::finish(engine, env, &mut Queue::uncapped());
    ask(party_step(
        engine,
        env,
        party::In::Watch {
            watcher,
            sign_in,
            subject: documents::Watched::Query { query },
            window: documents::Window { rows: ONE_WATCH_ROW, after: None },
        },
    ))
}

fn deliver_part(
    engine: &mut Engine,
    env: &Env<crate::Limits>,
    watcher: Token,
    connector: jig_domain_contract::Connector,
    token: Token,
) {
    let mut delivery = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Connector(
            connector,
            jig_domain_contract::Up::Parts(parts::Up::Lines {
                token,
                parts: List::from_boxed(Box::new([parts::MadePart::Nothing])),
            }),
        ),
        &mut delivery,
    );
    let Some(Request::Held(Peer::Party(party::Out::Delivery { watcher: named, .. }))) = delivery.pop() else {
        panic!("a delivered part")
    };
    assert_eq!(named, watcher);
    assert!(party_step(engine, env, party::In::Delivered { watcher }).is_empty());
    engine::reclaim(engine);
}

#[test]
fn rerouting_a_held_descendant_refreshes_the_ancestors_watched_part() {
    let (mut engine, env) = fixture(GATHERING, &[None]);
    let revision = hold_first(&mut engine, &env);
    send_task(&mut engine.core, &env.limits, route_first(revision, tasks::EscalationHolder::Task(PARENT), 1));
    let phase = engine.core.tasks.task(FIRST).unwrap().phase.clone();

    let watcher = Token::new(14);
    // The delegate cannot touch this query as a row in its own right.
    let query = documents::TaskQuery { executor: Some(documents::ExecutorKind::Procedure), ..parent_query(&engine) };
    let (connector, first) = watch_query(&mut engine, &env, query, watcher);
    assert_eq!(row_facts(&first).task, PARENT);
    let [before] = row_facts(&first).descendants.as_slice() else { panic!("one descendant") };
    assert_eq!(before.decision, Some(HoldDecision::Task(PARENT)));
    deliver_part(&mut engine, &env, watcher, connector, first.token);

    let mut out = Queue::uncapped();
    test_access::step_core(
        &mut engine,
        &env,
        test_access::CoreEvent::Tasks(route_first(revision, tasks::EscalationHolder::Person(PARTY), 2)),
        &mut out,
    );
    let held = engine.core.tasks.task(FIRST).unwrap();
    assert_eq!(held.revisions.hold, revision);
    assert_eq!(held.phase, phase);

    let mut refresh = Queue::uncapped();
    engine::finish(&mut engine, &env, &mut refresh);
    let (_, refreshed) = ask(refresh);
    assert_eq!(row_facts(&refreshed).task, PARENT);
    assert_eq!(
        row_facts(&refreshed).descendants.as_slice(),
        [Descendant { decision: Some(HoldDecision::OutsideProject), ..*before }]
    );
}

#[test]
fn a_record_kept_for_a_watched_task_asks_for_its_part_again() {
    let (mut engine, env) = fixture_reading(GATHERING, &[None], true);
    let watcher = Token::new(14);
    let query = parent_query(&engine);
    let (connector, first) = watch_query(&mut engine, &env, query, watcher);
    deliver_part(&mut engine, &env, watcher, connector, first.token);
    // Nothing is asked again while nothing is marked.
    let mut quiet = Queue::uncapped();
    engine::finish(&mut engine, &env, &mut quiet);
    assert!(!quiet.iter().any(|request| matches!(request, Request::Ask(_, Ask::Parts(_)))));
    let marked = jig_domain_contract::Up::Parts(parts::Up::Marked { tasks: List::from_boxed(Box::new([PARENT])) });
    engine::step(&mut engine, &env, Event::Connector(connector, marked), &mut Queue::uncapped());
    let mut refresh = Queue::uncapped();
    engine::finish(&mut engine, &env, &mut refresh);
    let (_, refreshed) = ask(refresh);
    assert_eq!(row_facts(&refreshed).task, PARENT);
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
    for (line, summary_only) in facts.delegate_lines.iter().zip([false, false, false, true, false]) {
        assert_eq!(line.summary_only, summary_only, "only the delegate joined from a summary is marked");
    }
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
