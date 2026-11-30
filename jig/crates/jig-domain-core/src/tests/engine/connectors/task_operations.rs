//! Resource and topic operations take the same decision as a task event.

use super::*;
use crate::engine::Class;
use crate::engine::Peer;
use crate::engine::host::Down;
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
    assert_eq!(hash.hash_one(direct.core()), hash.hash_one(port.core()), "same core state after the operation");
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
        None => tasks::Event::Hold { task, why },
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
    let tasks::Phase::Held { why: held, source: kept, .. } = &port.core().tasks.task(task).unwrap().phase else {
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
        let writer = port.core().tasks.writer(&resource).expect("writer reserved");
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
        let slot = port.core().tasks.writer(&resource);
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
    assert!(port.core().tasks.task(CHILD).unwrap().holdings.is_empty());
    assert_eq!(port.core().tasks.task(ROOT).unwrap().holdings.as_ref(), [holding]);
    assert_eq!(port.core().tasks.holder(&resource), Some(ROOT));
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
    assert_eq!(port.core().tasks.task(TASK).unwrap().subscriptions.as_ref(), [subscription]);
    let word = ops::Word {
        number: 47, // Already numbered; it must not take the engine's next message number.
        from: ops::Party::Task(TASK),
        kind: ops::MessageKind::News { subscription: SUBSCRIPTION, class: topics::NewsClass::Kept },
        words: Box::from(b"kept notice".as_slice()),
        at: env.wall,
        hits: 1,
        eligible: false,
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
    let row = port.core().tasks.task(TASK).unwrap();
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
    assert!(port.core().tasks.task(TASK).unwrap().subscriptions.is_empty());
}

fn assert_hold_notices(out: &Queue<Request>, expected: &[(Connector, resources::Ask)]) {
    let mut expected = expected.iter();
    for request in out {
        if let Request::Ask(
            connector,
            contract::Ask::Resources(
                ask @ (resources::Ask::Hold { .. }
                | resources::Ask::HoldTaken { .. }
                | resources::Ask::HoldReleased { .. }
                | resources::Ask::WriterTaken { .. }
                | resources::Ask::WriterFreed { .. }),
            ),
        ) = request
        {
            assert_eq!(expected.next(), Some(&(*connector, ask.clone())), "unexpected notice");
        }
    }
    assert_eq!(expected.next(), None, "missing resource notice");
}

fn take_recipe_hold() -> (Engine, Env<Limits>, resources::Name, tasks::Recipes, Queue<Request>) {
    let (mut core, limits) = tree_core_with_write_hold();
    let resource = resources::Name { connector: DECLARER.0, path: Box::new([Box::from(b"held".as_slice())]) };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Resource {
            name: resource.clone(),
            hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits },
        },
    );
    let mut member = new_row(&core, ROOT, tasks::Funder::Period { project: PROJECT, period: 1 }, None);
    member.holdings = Box::new([tasks::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None }]);
    let recipes = tasks::Recipes {
        name: b"sample".as_slice().into(),
        source: b"example work".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([crate::tests::request_context::recipe(
            START_RECIPE,
            tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
            Box::new([]),
        )]),
    };
    member.recipe = Some(START_RECIPE.into());
    member.recipes = Some(Box::new(recipes.clone()));
    let mut engine = Engine::from_core(core);
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        &mut engine,
        &env,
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
    (engine, env, resource, recipes, out)
}

#[test]
fn only_the_resource_connector_learns_each_live_hold_and_writer_change() {
    let (mut engine, env, resource, recipes, out) = take_recipe_hold();
    let mut context = engine.core().tasks.task_context(ROOT).expect("the holder is live");
    context.task = ROOT;
    context.executor = tasks::Executor::Agent { charter: 1 };
    context.recipe = Some(START_RECIPE.into());
    context.recipes = Some(Box::new(recipes));
    assert_hold_notices(
        &out,
        &[(
            DECLARER,
            resources::Ask::Hold { task: ROOT, resource: resource.clone(), entry: FIRST_HOLD_ENTRY, context },
        )],
    );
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
    let out = cancel_holder(&mut engine, &env);
    assert_hold_notices(&out, &[(DECLARER, resources::Ask::HoldReleased { task: ROOT, resource })]);
    assert!(engine.core().tasks.task(ROOT).is_none());
}

fn cancel_holder(engine: &mut Engine, env: &Env<Limits>) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        engine,
        env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(OWNER),
            by: tasks::Party::Person(PERSON),
            operation: tasks::Cancel { task: ROOT, reason: Box::new([]), grace: None, message: None },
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
fn holder_context_answers_only_for_the_connectors_current_holder() {
    let (mut engine, env, _, recipes, _) = take_recipe_hold();
    let answers = ask_contexts(&mut engine, &env, DECLARER, Box::new([CHILD, ROOT]));
    let [
        requests::NamedTask { task: CHILD, context: None },
        requests::NamedTask { task: ROOT, context: Some(context) },
    ] = answers.as_ref()
    else {
        panic!("expected no context for an unknown task, then the current holder's context: {answers:?}");
    };
    assert_eq!(
        (context.task, context.recipe.as_deref(), context.recipes.as_deref()),
        (ROOT, Some(START_RECIPE), Some(&recipes))
    );
    assert_eq!(ask_holder(&mut engine, &env, EMPTY, ROOT), None, "not the holder's connector");
    drop(cancel_holder(&mut engine, &env));
    assert_eq!(ask_holder(&mut engine, &env, DECLARER, ROOT), None, "released hold");
}

#[test]
fn holder_context_reads_recipes_after_a_work_moves() {
    const MOVED_REVISION: u64 = 2;
    let (mut engine, env, _, mut recipes, _) = take_recipe_hold();
    drop(ask_holder(&mut engine, &env, DECLARER, ROOT));
    recipes.revision = MOVED_REVISION;
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Application(application::In::MoveRecipes { root: ROOT, recipes: Box::new(recipes.clone()) }),
        &mut out,
    );
    let context = ask_holder(&mut engine, &env, DECLARER, ROOT).expect("holder after recipes move");
    assert_eq!(context.recipes.as_deref(), Some(&recipes));
}

#[test]
fn holder_context_includes_a_delegate_with_only_a_writer_slot() {
    let (mut engine, env, resource, _, _) = take_recipe_hold();
    let mut child = new_row(engine.core(), CHILD, tasks::Funder::Task(ROOT), None);
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(ROOT), Box::new([child]));
    assert_eq!(ask_holder(&mut engine, &env, DECLARER, CHILD), None, "a live task with no hold or slot");
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(
            DECLARER,
            Up::Resources(resources::Up::Writer { reply: ReplyTo::new(OWNER), task: CHILD, resource, entry: ENTRY }),
        ),
        &mut out,
    );
    let context = ask_holder(&mut engine, &env, DECLARER, CHILD).expect("writer of the holder's delegate");
    assert_eq!(context.task, CHILD);
}

#[test]
fn task_context_includes_a_member_waiting_to_take_its_holding() {
    let (mut engine, env, resource, _, _) = take_recipe_hold();
    let mut waiting = new_row(engine.core(), CHILD, tasks::Funder::Period { project: PROJECT, period: 1 }, None);
    waiting.dependencies = Box::new([ROOT]);
    waiting.holdings = Box::new([resources::Holding::Write { resource, kind: 1, idle_bound: None }]);
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(PERSON), Box::new([waiting]));
    let context = ask_holder(&mut engine, &env, DECLARER, CHILD).expect("waiting member's declared holding");
    assert_eq!((context.task, context.phase, context.pending.as_ref()), (CHILD, tasks::Phase::Waiting, &[ROOT][..]));
}

#[test]
fn task_context_batches_use_the_staged_request_bound() {
    let (mut engine, mut env, _, _, _) = take_recipe_hold();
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
    assert_eq!(engine.core().tasks.writer(&resource).unwrap().writer, resources::Writer::Effect { entry: ENTRY });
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
    assert_eq!(engine.core().tasks.writer(&resource).unwrap().writer, resources::Writer::Effect { entry: WAITING });
}
