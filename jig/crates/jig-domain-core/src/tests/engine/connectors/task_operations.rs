//! Resource and topic operations take the same decision as a task event.

use super::*;
use crate::engine::Class;
use crate::engine::Peer;
use crate::engine::host::Down;
use crate::test_access;
use crate::tests::{new_row, send_task, tree_core_with_write_hold};
use jig_domain_link::LinkDown;

const ROOT: u64 = 1;
const CHILD: u64 = 2;
const START_RECIPE: &[u8] = b"start";
const FIRST_HOLD_ENTRY: u64 = 1;

#[test]
fn connector_task_operations_keep_the_task_event_decision() {
    for source in [
        None,
        Some(Box::new(ops::HoldSource::Account {
            connector: DECLARER.0,
            entry: None,
            words: Box::from(b"the connector held its work".as_slice()),
        })),
    ] {
        hold(source);
    }
    writer_and_retained();
    interests_and_notice();
}

fn same_operation(
    direct: &mut Engine,
    port: &mut Engine,
    env: &Env<Limits>,
    connector: Connector,
    event: tasks::Event,
    up: Up,
    new_work: bool,
) -> Queue<Request> {
    let direct_event = CoreEvent::Tasks(event);
    let input = Event::Connector(connector, up);
    assert_eq!(direct_event.new_work(), new_work);
    assert_eq!(engine::class(&input), if new_work { Class::New } else { Class::Taken }, "{input:?}");
    let mut expected = Queue::uncapped();
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(direct, env, direct_event, &mut expected);
    engine::step(port, env, input, &mut out);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(hash.hash_one(&expected), hash.hash_one(&out), "{expected:?} differs from {out:?}");
    assert_eq!(
        hash.hash_one(test_access::core(direct)),
        hash.hash_one(test_access::core(port)),
        "same core state after the operation"
    );
    out
}

fn hold(source: Option<Box<ops::HoldSource>>) {
    use super::super::hosts::{RUN, assigned};

    let (mut direct, env, attempt) = assigned();
    let (mut port, _, assigned_attempt) = assigned();
    assert_eq!(attempt, assigned_attempt);
    let task = RUN.raw();
    for core in [&mut direct.core, (&mut port.core)] {
        send_task(core, &env.limits, tasks::Event::Started { task, attempt: attempt.raw() });
        let tasks::Phase::Active(tasks::Active::Running { .. }) = core.tasks.task(task).unwrap().phase else {
            panic!("fixture is running");
        };
    }
    let why = ops::Hold::Effects;
    let event = match &source {
        Some(source) => tasks::Event::HoldFrom { task, why, source: source.clone() },
        None => tasks::Event::HoldTask { task, why },
    };
    let out = same_operation(
        &mut direct,
        &mut port,
        &env,
        EMPTY, // An empty declaration need not claim the task or declare a resource kind.
        event,
        Up::Resources(resources::Up::Hold { fence: None, task, why, source: source.clone() }),
        true,
    );
    let tasks::Phase::Held { why: held, source: kept, .. } = &test_access::core(&port).tasks.task(task).unwrap().phase
    else {
        panic!("the running task was held");
    };
    assert_eq!((*held, kept), (why, &source));
    let mut resumes = List::with_capacity(1);
    for request in &out {
        if let Request::Held(Peer::Resume(resume)) = request {
            resumes.push(*resume).expect("one stop after durability");
        }
    }
    let [resume] = resumes.as_slice() else { panic!("a held stop: {out:?}") };
    let mut released = Queue::uncapped();
    engine::step(&mut port, &env, Event::Resume(*resume), &mut released);
    let mut stopped = false;
    for request in &released {
        if let Request::Held(Peer::Host(_, Down::Link(LinkDown::Cancel { run, attempt: cancelled }, _))) = request {
            assert_eq!((*run, *cancelled), (RUN, attempt));
            assert!(!stopped, "stop the live attempt once");
            stopped = true;
        }
    }
    assert!(stopped, "stop the live attempt: {released:?}");
}

fn write_tree(resource: &resources::Name, holding: &resources::Holding) -> (Engine, Env<Limits>) {
    let (mut core, limits) = tree_core_with_write_hold();
    let hold = tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits };
    send_task(&mut core, &limits, tasks::Event::Resource { name: resource.clone(), hold });
    send_task(
        &mut core,
        &limits,
        tasks::Event::ResourceAccess {
            project: PROJECT,
            name: resource.clone(),
            access: tasks::ResourceAccess::Writable,
        },
    );
    let root = new_row(&core, ROOT, tasks::Funder::Period { project: PROJECT, period: 1 }, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([root]));
    let mut child = new_row(&core, CHILD, tasks::Funder::Task(ROOT), None);
    child.holdings = Box::new([holding.clone()]);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(ROOT), Box::new([child]));
    assert_eq!(core.tasks.holder(resource), Some(CHILD));
    (Engine::from_core(core), Env { limits, now: Time::ZERO, wall: Wall::EPOCH })
}

fn writer_and_retained() {
    const OTHER_ENTRY: u64 = ENTRY + 1;
    let resource = resources::Name { connector: EMPTY.0, path: Box::new([Box::from(b"held".as_slice())]) };
    let holding = resources::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None };
    let (mut direct, env) = write_tree(&resource, &holding);
    let (mut port, _) = write_tree(&resource, &holding);
    let reply = || ReplyTo::new(OWNER);
    let mut kept = None;
    for _ in 0_u8..2 {
        drop(same_operation(
            &mut direct,
            &mut port,
            &env,
            EMPTY,
            tasks::Event::EffectInFlight { reply_to: reply(), task: CHILD, resource: resource.clone(), entry: ENTRY },
            Up::Resources(resources::Up::Writer {
                reply: reply(),
                task: CHILD,
                resource: resource.clone(),
                entry: ENTRY,
            }),
            false,
        ));
        let writer = test_access::core(&port).tasks.writer(&resource).expect("writer reserved");
        assert_eq!(writer.writer, resources::Writer::Effect { entry: ENTRY });
        assert_eq!(*kept.get_or_insert(writer.number), writer.number, "taking the same slot again is idempotent");
    }
    for (entry, freed) in [(OTHER_ENTRY, false), (ENTRY, true)] {
        drop(same_operation(
            &mut direct,
            &mut port,
            &env,
            EMPTY,
            tasks::Event::EffectSettled { resource: resource.clone(), entry, task: None },
            Up::Resources(resources::Up::WriterFreed { resource: resource.clone(), entry }),
            false,
        ));
        let slot = test_access::core(&port).tasks.writer(&resource);
        if freed {
            assert!(slot.is_none());
        } else {
            assert_eq!(slot.unwrap().writer, resources::Writer::Effect { entry: ENTRY });
        }
    }
    for core in [&mut direct.core, (&mut port.core)] {
        send_task(
            core,
            &env.limits,
            tasks::Event::Fail {
                reply_to: reply(),
                by: tasks::Party::Deployment { project: PROJECT },
                operation: tasks::Fail { task: CHILD, reason: Box::from(b"child failed".as_slice()) },
            },
        );
        send_task(core, &env.limits, tasks::Event::EffectsSettled { task: CHILD });
        let tasks::Phase::Closing(closing) = &core.tasks.task(CHILD).unwrap().phase else {
            panic!("failed child closing")
        };
        assert_eq!(closing.stage, tasks::Stage::Releases);
        assert_eq!(core.tasks.holder(&resource), Some(CHILD));
    }
    drop(same_operation(
        &mut direct,
        &mut port,
        &env,
        EMPTY,
        tasks::Event::Retained { task: CHILD, root: ROOT, holding: holding.clone() },
        Up::Resources(resources::Up::Retained { task: CHILD, root: ROOT, holding: holding.clone() }),
        false,
    ));
    assert!(test_access::core(&port).tasks.task(CHILD).unwrap().holdings.is_empty());
    assert_eq!(test_access::core(&port).tasks.task(ROOT).unwrap().holdings.as_ref(), [holding]);
    assert_eq!(test_access::core(&port).tasks.holder(&resource), Some(ROOT));
}

fn interests_and_notice() {
    let (mut direct, env) = engine_with_subscribing_run();
    let (mut port, _) = engine_with_subscribing_run();
    let reserve = |engine: &mut Engine| {
        ReplyTo::new(engine.core.reserve_connector_subscription(OWNER, CALL, SUBSCRIPTION, DECLARER.0, TOPIC).unwrap())
    };
    let direct_reply = reserve(&mut direct);
    let port_reply = reserve(&mut port);
    let subscription = topics::Subscription {
        number: SUBSCRIPTION,
        kind: ops::SubscriptionKind::Topic { connector: DECLARER.0, topic: TOPIC },
    };
    let out = same_operation(
        &mut direct,
        &mut port,
        &env,
        DECLARER,
        tasks::Event::SubscribeTopic { reply_to: direct_reply, task: TASK, subscription },
        Up::Topics(topics::Up::Subscribe { reply: port_reply, task: TASK, subscription }),
        true,
    );
    assert_subscription_answer(
        &out,
        CALL,
        Some(topics::Ask::Subscribed { request: OWNER, key: CALL, subscription: SUBSCRIPTION, topic: TOPIC }),
        &crate::CallPart::Subscribed { subscription: SUBSCRIPTION },
    );
    assert_eq!(test_access::core(&port).tasks.task(TASK).unwrap().subscriptions.as_ref(), [subscription]);
    let word = ops::Word {
        forced: false,
        number: 47, // Already numbered; it must not take the engine's next message number.
        from: ops::Party::Task(TASK),
        kind: ops::MessageKind::News { subscription: SUBSCRIPTION, class: topics::NewsClass::Kept },
        words: Box::from(b"kept notice".as_slice()),
        at: env.wall,
        hits: 1,
        eligible: false,
        each: false,
        passed: None,
    };
    drop(same_operation(
        &mut direct,
        &mut port,
        &env,
        DECLARER,
        tasks::Event::Notice { task: TASK, word: word.clone() },
        Up::Topics(topics::Up::Notice { task: TASK, word: word.clone() }),
        true,
    ));
    let row = test_access::core(&port).tasks.task(TASK).unwrap();
    assert_eq!(row.last_message, word.number);
    assert_eq!(row.inbox.last(), Some(&word));
    let reply = || ReplyTo::new(Token::new(88));
    drop(same_operation(
        &mut direct,
        &mut port,
        &env,
        DECLARER,
        tasks::Event::Unsubscribe { reply_to: reply(), task: TASK, subscription: SUBSCRIPTION },
        Up::Topics(topics::Up::Unsubscribe { reply: reply(), task: TASK, subscription: SUBSCRIPTION }),
        true,
    ));
    assert!(test_access::core(&port).tasks.task(TASK).unwrap().subscriptions.is_empty());
}

fn hold_notices(out: &Queue<Request>) -> impl Iterator<Item = (Connector, &resources::Ask)> {
    let mut notices = List::with_capacity(out.len());
    for request in out {
        if let Request::Ask(
            connector,
            contract::Ask::Resources(
                ask @ (resources::Ask::Hold { .. }
                | resources::Ask::HoldTaken { .. }
                | resources::Ask::HoldClaimed { .. }
                | resources::Ask::HolderMoved { .. }
                | resources::Ask::HolderWorkMoved { .. }
                | resources::Ask::HoldReleased { .. }
                | resources::Ask::WriterTaken { .. }
                | resources::Ask::WriterFreed { .. }),
            ),
        ) = request
        {
            notices.push((*connector, ask)).expect("subset of the decision's outputs");
        }
    }
    notices.into_boxed().into_iter()
}

fn assert_hold_notices(out: &Queue<Request>, expected: &[(Connector, resources::Ask)]) {
    let mut notices = hold_notices(out);
    for (connector, ask) in expected {
        assert_eq!(notices.next(), Some((*connector, ask)), "expected resource notices {expected:?}");
    }
    assert!(notices.next().is_none(), "unexpected resource notice: {out:?}");
}

fn make_task(engine: &mut Engine, env: &Env<Limits>, member: tasks::New) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        engine,
        env,
        CoreEvent::Tasks(tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(OWNER),
            creator: tasks::Party::Person(PERSON),
            batch: Box::new([member]),
        }),
        &mut out,
    );
    out
}

const PERIOD: tasks::Funder = tasks::Funder::Period { project: PROJECT, period: 1 };
const DECLARED: &[u8] = b"held";
const SECOND_HOLD: &[u8] = b"second";

fn resource(path: &[u8]) -> resources::Name {
    resources::Name { connector: DECLARER.0, path: Box::new([path.into()]) }
}

fn report_write(engine: &mut Engine, env: &Env<Limits>, path: &[u8]) -> resources::Name {
    let name = resource(path);
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::Resource { name: name.clone(), hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits } },
    );
    name
}

fn write(resource: resources::Name) -> tasks::Holding {
    tasks::Holding::Write { resource, kind: 1, idle_bound: None }
}

fn work_recipes() -> tasks::Recipes {
    let mut start = crate::tests::request_context::recipe(
        START_RECIPE,
        tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
        Box::new([]),
    );
    start.parameters = Box::new([ops::Parameter::Number { name: 1, value: 42 }]);
    tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: Box::new([]),
        source: b"example work".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([start]),
    }
}

fn task_with_work(core: &Core, number: u64) -> tasks::New {
    let mut member = new_row(core, number, PERIOD, None);
    member.recipe = Some(START_RECIPE.into());
    member.recipes = Some(Box::new(work_recipes()));
    member
}

fn hold_world() -> (Engine, Env<Limits>) {
    let (core, limits) = tree_core_with_write_hold();
    (Engine::from_core(core), Env { limits, now: Time::ZERO, wall: Wall::EPOCH })
}

fn take_recipe_hold() -> (Engine, Env<Limits>, resources::Name, Queue<Request>) {
    let (mut engine, env) = hold_world();
    let resource = report_write(&mut engine, &env, DECLARED);
    let mut member = task_with_work(test_access::core(&engine), ROOT);
    member.holdings = Box::new([write(resource.clone())]);
    let out = make_task(&mut engine, &env, member);
    (engine, env, resource, out)
}

fn assert_recipe_facts(context: &ops::RunContext, task: u64, recipes: &tasks::Recipes) {
    assert_eq!(
        (context.task, context.executor, context.recipe.as_deref(), context.recipes.as_deref()),
        (task, tasks::Executor::Agent { charter: 1 }, Some(START_RECIPE), Some(recipes)),
    );
}

#[test]
fn only_the_resource_connector_learns_each_live_hold_and_writer_change() {
    let (mut engine, env, resource, out) = take_recipe_hold();
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::HoldClaimed { task: ROOT, resource: claimed, .. })) = notices.next() else {
        panic!("expected a declared hold: {out:?}");
    };
    assert_eq!(claimed, &resource);
    let Some((DECLARER, resources::Ask::Hold { task: ROOT, resource: taken, entry: FIRST_HOLD_ENTRY, context })) =
        notices.next()
    else {
        panic!("expected a taken hold: {out:?}");
    };
    assert_eq!(taken, &resource);
    assert_recipe_facts(context, ROOT, &work_recipes());
    assert!(notices.next().is_none());
    let reply = || ReplyTo::new(OWNER);
    let writer = resources::Writer::Effect { entry: ENTRY };
    for (up, notice) in [
        (
            resources::Up::Writer { reply: reply(), task: ROOT, resource: resource.clone(), entry: ENTRY },
            resources::Ask::WriterTaken { task: Some(ROOT), resource: resource.clone(), writer },
        ),
        (
            resources::Up::WriterFreed { resource: resource.clone(), entry: ENTRY },
            resources::Ask::WriterFreed { task: Some(ROOT), resource: resource.clone(), writer },
        ),
    ] {
        let mut out = Queue::uncapped();
        engine::step(&mut engine, &env, Event::Connector(DECLARER, Up::Resources(up)), &mut out);
        assert_hold_notices(&out, &[(DECLARER, notice)]);
    }
    let out = cancel_task(&mut engine, &env, ROOT);
    assert_hold_notices(&out, &[(DECLARER, resources::Ask::HoldReleased { task: ROOT, resource })]);
    assert!(test_access::core(&engine).tasks.task(ROOT).is_none());
}

fn cancel_task(engine: &mut Engine, env: &Env<Limits>, task: u64) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        engine,
        env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(OWNER),
            by: tasks::Party::Person(PERSON),
            operation: tasks::Cancel { task, reason: Box::new([]), grace: None, message: None },
        }),
        &mut out,
    );
    out
}

fn ask_contexts(
    engine: &mut Engine,
    env: &Env<Limits>,
    connector: Connector,
    tasks: Box<[u64]>,
) -> Box<[requests::NamedTask]> {
    let mut out = Queue::uncapped();
    let input = Event::Connector(connector, Up::Resources(resources::Up::TaskContexts { request: OWNER, tasks }));
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(engine, env, input, &mut out);
    let Some(Request::Ask(answerer, contract::Ask::Resources(resources::Ask::TaskContexts { request, tasks }))) =
        out.pop()
    else {
        panic!("holder facts must answer the connector in the same step: {out:?}");
    };
    assert_eq!((answerer, request), (connector, OWNER));
    assert!(out.is_empty(), "the exchange advances no other work");
    tasks
}

fn ask_holder(engine: &mut Engine, env: &Env<Limits>, connector: Connector, task: u64) -> Option<Box<ops::RunContext>> {
    let mut answers = ask_contexts(engine, env, connector, Box::new([task])).into_iter();
    let answer = answers.next().expect("one task asked");
    assert_eq!(answer.task, task);
    assert!(answers.next().is_none());
    answer.context
}

#[test]
fn a_holder_has_no_context_outside_restoration() {
    let (mut engine, env, _, _) = take_recipe_hold();
    let answers = ask_contexts(&mut engine, &env, DECLARER, Box::new([CHILD, ROOT]));
    assert_eq!(
        answers.as_ref(),
        &[
            requests::NamedTask { task: CHILD, context: None, handed_down: None, live_conversation_requester: None },
            requests::NamedTask { task: ROOT, context: None, handed_down: None, live_conversation_requester: None },
        ]
    );
}

#[test]
fn an_entryless_hold_tells_its_holders_recipe_and_executor() {
    const SLOT_KIND: u16 = 2;
    let (mut engine, env) = hold_world();
    let pool = resource(DECLARED);
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::Resource { name: pool.clone(), hold: tasks::HoldKind::Pooled { taken: tasks::Taken::Waits } },
    );
    send_task(&mut engine.core, &env.limits, tasks::Event::Slots { pool: pool.clone(), slots: 1 });
    let mut member = task_with_work(test_access::core(&engine), ROOT);
    member.holdings = Box::new([tasks::Holding::Slot { pool: pool.clone(), kind: SLOT_KIND }]);
    let out = make_task(&mut engine, &env, member);
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::HoldTaken { task: ROOT, resource, context })) = notices.next() else {
        panic!("expected an entryless hold: {out:?}");
    };
    assert_eq!(resource, &pool);
    assert_recipe_facts(context, ROOT, &work_recipes());
    assert!(notices.next().is_none());
}

#[test]
fn a_recipe_move_tells_the_holder_connector_once() {
    const MOVED_REVISION: u64 = 2;
    let (mut engine, env) = hold_world();
    let mut member = task_with_work(test_access::core(&engine), ROOT);
    member.holdings = Box::new([
        write(report_write(&mut engine, &env, DECLARED)),
        write(report_write(&mut engine, &env, SECOND_HOLD)),
    ]);
    drop(make_task(&mut engine, &env, member));
    let mut recipes = work_recipes();
    recipes.revision = MOVED_REVISION;
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Application(application::In::MoveRecipes { root: ROOT, recipes: Box::new(recipes.clone()) }),
        &mut out,
    );
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::HolderMoved { task: ROOT, context })) = notices.next() else {
        panic!("expected the moved holder facts: {out:?}");
    };
    assert_recipe_facts(context, ROOT, &recipes);
    assert!(notices.next().is_none(), "one notice to the holding connector, none to any other");
}

#[test]
fn a_phase_move_reaches_the_resource_connector_once() {
    let (mut engine, env, _, _) = take_recipe_hold();
    let mut out = Queue::uncapped();
    let why = ops::Hold::Effects;
    engine::step(
        &mut engine,
        &env,
        Event::Connector(DECLARER, Up::Resources(resources::Up::Hold { fence: None, task: ROOT, why, source: None })),
        &mut out,
    );
    let core = test_access::core(&engine);
    let mut context = core.tasks.task_context(ROOT).expect("held task");
    context.handed_down = core.handed_down(ROOT);
    assert_eq!(context.phase, ops::Phase::Held { was: ops::Was::Active(ops::Active::Due), why, source: None });
    assert_hold_notices(&out, &[(DECLARER, resources::Ask::HolderMoved { task: ROOT, context })]);
}

#[test]
fn a_writer_without_a_hold_has_no_context_outside_restoration() {
    let (mut engine, env, resource, _) = take_recipe_hold();
    let mut child = new_row(test_access::core(&engine), CHILD, tasks::Funder::Task(ROOT), None);
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(ROOT), Box::new([child]));
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(
            DECLARER,
            Up::Resources(resources::Up::Writer {
                reply: ReplyTo::new(OWNER),
                task: CHILD,
                resource: resource.clone(),
                entry: ENTRY,
            }),
        ),
        &mut out,
    );
    assert_hold_notices(
        &out,
        &[(
            DECLARER,
            resources::Ask::WriterTaken {
                task: Some(CHILD),
                resource,
                writer: resources::Writer::Effect { entry: ENTRY },
            },
        )],
    );
    assert_eq!(ask_holder(&mut engine, &env, DECLARER, CHILD), None);
}

fn waiting_claim() -> (Engine, Env<Limits>, resources::Name, Queue<Request>) {
    let (mut engine, env) = hold_world();
    let resource = report_write(&mut engine, &env, DECLARED);
    let prerequisite = new_row(test_access::core(&engine), ROOT, PERIOD, None);
    drop(make_task(&mut engine, &env, prerequisite));
    let mut waiting = task_with_work(test_access::core(&engine), CHILD);
    waiting.dependencies = Box::new([ROOT]);
    waiting.holdings = Box::new([write(resource.clone())]);
    let out = make_task(&mut engine, &env, waiting);
    (engine, env, resource, out)
}

#[test]
fn a_claimant_has_no_context_outside_restoration() {
    let (mut engine, env, _, _) = waiting_claim();
    assert_eq!(ask_holder(&mut engine, &env, DECLARER, CHILD), None);
}

#[test]
fn making_a_waiting_member_tells_its_write_claim() {
    let (_, _, resource, out) = waiting_claim();
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::HoldClaimed { task: CHILD, resource: claimed, context })) = notices.next()
    else {
        panic!("expected a pending hold claim: {out:?}");
    };
    assert_eq!(claimed, &resource);
    assert_eq!((&context.phase, context.pending.as_ref()), (&tasks::Phase::Waiting, &[ROOT][..]));
    assert_recipe_facts(context, CHILD, &work_recipes());
    assert!(notices.next().is_none(), "the claim is not taken yet");
}

#[test]
fn activating_a_claimant_still_tells_its_taken_hold() {
    const ATTEMPT: u64 = 1;
    let (mut engine, env, resource, _) = waiting_claim();
    crate::tests::request_context::claim(&mut engine.core, &env.limits, ATTEMPT);
    send_task(&mut engine.core, &env.limits, tasks::Event::Started { task: ROOT, attempt: ATTEMPT });
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Tasks(tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(OWNER),
            task: ROOT,
            attempt: ATTEMPT,
            end: tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready.".as_slice().into() },
                cancel_delegates: false,
            },
            saved: None,
            cause: tasks::Cause::Priced { cumulative: 0 },
            stopped: jig_domain_tasks::RunStop::empty(),
        }),
        &mut out,
    );
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::Hold { task: CHILD, resource: taken, entry: FIRST_HOLD_ENTRY, context })) =
        notices.next()
    else {
        panic!("expected a taken hold: {out:?}");
    };
    assert_eq!(taken, &resource);
    assert_recipe_facts(context, CHILD, &work_recipes());
    assert!(notices.next().is_none());
}

#[test]
fn cancelling_a_waiting_member_releases_its_untaken_claim() {
    let (mut engine, env, resource, _) = waiting_claim();
    let out = cancel_task(&mut engine, &env, CHILD);
    assert_hold_notices(&out, &[(DECLARER, resources::Ask::HoldReleased { task: CHILD, resource })]);
}

#[test]
fn task_context_batches_use_the_staged_request_bound() {
    let (mut engine, mut env, _, _) = take_recipe_hold();
    env.limits.tasks.references = 1;
    let answers = ask_contexts(&mut engine, &env, DECLARER, Box::new([ROOT, CHILD]));
    assert!(answers.is_empty(), "an oversized batch admits no work");
}

#[test]
fn a_busy_effect_writer_is_refused_and_can_retry_after_the_slot_is_freed() {
    const WAITING: u64 = ENTRY + 1;
    let resource = resources::Name { connector: EMPTY.0, path: Box::new([Box::from(b"held".as_slice())]) };
    let holding = resources::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None };
    let (mut engine, env) = write_tree(&resource, &holding);
    let take = |entry| {
        Event::Connector(
            EMPTY,
            Up::Resources(resources::Up::Writer {
                reply: ReplyTo::new(OWNER),
                task: CHILD,
                resource: resource.clone(),
                entry,
            }),
        )
    };
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, take(ENTRY), &mut out);
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, take(WAITING), &mut out);
    assert_hold_notices(&out, &[]);
    let mut refused = false;
    for request in &out {
        if let Request::Now(Peer::Application(application::Out::RequestRefused { request, problem })) = request {
            assert!(!refused, "one refusal per request");
            assert_eq!((*request, problem.task, problem.why), (OWNER, Some(CHILD), tasks::Refusal::HoldTaken));
            refused = true;
        }
    }
    assert!(refused, "the busy take must say why");
    assert_eq!(
        test_access::core(&engine).tasks.writer(&resource).unwrap().writer,
        resources::Writer::Effect { entry: ENTRY }
    );
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(EMPTY, Up::Resources(resources::Up::WriterFreed { resource: resource.clone(), entry: ENTRY })),
        &mut out,
    );
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, take(WAITING), &mut out);
    assert_hold_notices(
        &out,
        &[(
            EMPTY,
            resources::Ask::WriterTaken {
                task: Some(CHILD),
                resource: resource.clone(),
                writer: resources::Writer::Effect { entry: WAITING },
            },
        )],
    );
    assert_eq!(
        test_access::core(&engine).tasks.writer(&resource).unwrap().writer,
        resources::Writer::Effect { entry: WAITING }
    );
}

#[test]
fn a_holder_tells_its_connector_that_grace_began() {
    let (mut engine, env, _, _) = take_recipe_hold();
    let mut out = Queue::uncapped();
    engine::core_event(
        &mut engine.core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(OWNER),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel {
                task: ROOT,
                reason: Box::new([]),
                grace: Some(skein_lib::Duration::from_secs(5)),
                message: Some(1),
            },
        }),
        &mut out,
    );
    let mut notices = hold_notices(&out);
    let Some((DECLARER, resources::Ask::HolderMoved { task: ROOT, context })) = notices.next() else {
        panic!("the holder tells its connector about grace: {out:?}");
    };
    assert!(context.in_grace);
    assert!(notices.next().is_none());
}

/// The same work collector encloses a decision's synchronous child routes.
fn work_events(
    engine: &mut Engine,
    env: &Env<Limits>,
    events: impl IntoIterator<Item = tasks::Event>,
) -> Box<[(u16, resources::Ask)]> {
    engine.core.tasks.begin_work_moves();
    for event in events {
        tasks::step(&mut engine.core.tasks, &env.with(env.limits.tasks), event, &mut Queue::uncapped());
    }
    engine.core.tasks.finish_work_moves().into_boxed()
}

#[test]
fn a_standing_write_holder_hears_its_work_moves_once_but_not_its_activity() {
    let (mut engine, env, _, _) = take_recipe_hold();
    let mut child = new_row(test_access::core(&engine), CHILD, tasks::Funder::Task(ROOT), None);
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(ROOT), Box::new([child]));
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(
            DECLARER,
            Up::Resources(resources::Up::Hold { fence: None, task: CHILD, why: ops::Hold::Effects, source: None }),
        ),
        &mut out,
    );
    let mut notices = hold_notices(&out);
    assert_eq!(
        notices.next(),
        Some((DECLARER, &resources::Ask::HolderWorkMoved { holder: ROOT, via: CHILD, task: CHILD }))
    );
    assert!(notices.next().is_none());
    let record = tasks::Event::RecordWords { reply_to: ReplyTo::new(OWNER), task: CHILD, messages: Box::new([]) };
    assert!(work_events(&mut engine, &env, [record]).is_empty(), "recording an activity is not a work move");

    let amendment = tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: Some(b"revise the work".as_slice().into()),
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        release: None,
        reason: b"review".as_slice().into(),
    };
    let proposal = |number| tasks::Event::ProposePerson {
        reply_to: ReplyTo::new(OWNER),
        proposal: tasks::PersonProposal {
            number,
            proposer: 1,
            project: PROJECT,
            reason: Box::new([]),
            action: tasks::PersonAction::Amend { task: CHILD, revision: 1, amendment: Box::new(amendment.clone()) },
            state: tasks::PersonProposalState::Pending { since: env.wall },
        },
    };
    let expected = [(DECLARER.0, resources::Ask::HolderWorkMoved { holder: ROOT, via: CHILD, task: CHILD })];
    assert_eq!(
        work_events(&mut engine, &env, [proposal(1), proposal(2)]).as_ref(),
        &expected,
        "saved Amend proposals share one mark"
    );
    let cancel = tasks::Event::Cancel {
        reply_to: ReplyTo::new(OWNER),
        by: tasks::Party::Task(ROOT),
        operation: tasks::Cancel { task: CHILD, reason: Box::new([]), grace: None, message: None },
    };
    let _closing = work_events(&mut engine, &env, [cancel]);
    let ended = work_events(
        &mut engine,
        &env,
        [tasks::Event::EffectsSettled { task: CHILD }, tasks::Event::Settled { task: CHILD }],
    );
    assert_eq!(ended.as_ref(), &expected, "work which ends still names its holder");
    assert!(engine.core.tasks.task(CHILD).is_none());
}
