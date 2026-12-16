//! The procedure owner hears task facts and step outcomes in decision order.
use crate::engine::Request;
use crate::tests::*;
use jig_domain_contract::{Ask, Connector, parts::ExecutorKind, procedures};

const OWNER: Connector = Connector(2);
const CODE: u32 = 1;
const GOAL_END: tasks::EndedBy = tasks::EndedBy::Closer(tasks::Closer { connector: OWNER.0, code: CODE });
const EXECUTOR: tasks::Executor = tasks::Executor::Procedure { connector: OWNER.0, code: CODE };
const PERSON: tasks::Party = tasks::Party::Person(1);
const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
const REPLY: Token = Token::new(u64::MAX);

fn world() -> (Core, Env<Limits>) {
    let (mut core, limits) = tree_core();
    core.lifecycle.set_opened_for_test(true);
    (core, Env { now: Time::ZERO, wall: Wall::from_nanos(12), limits })
}

fn task(core: &mut Core, env: &Env<Limits>, event: tasks::Event) -> Queue<Output> {
    step(core, env, CoreEvent::Tasks(event))
}

fn make(core: &mut Core, env: &Env<Limits>, creator: tasks::Party, batch: Box<[tasks::New]>) -> Queue<Output> {
    task(
        core,
        env,
        tasks::Event::Make {
            creator,
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(REPLY),
            batch,
        },
    )
}

fn asks(mut out: Queue<Output>) -> List<procedures::Ask> {
    let mut asks = List::uncapped();
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Ask(connector, Ask::Procedures(ask))) = output {
            assert_eq!(connector, OWNER, "no other connector hears the procedure's asks");
            asks.push(ask).expect("procedure fixture asks");
        }
    }
    asks
}

fn append(notices: &mut List<procedures::Ask>, more: List<procedures::Ask>) {
    for ask in more.into_boxed() {
        notices.push(ask).expect("procedure fixture asks");
    }
}

fn start(core: &mut Core, env: &Env<Limits>) -> List<procedures::Ask> {
    assert_eq!(core.due(env.now, env.wall), Some(Timer::Activate));
    asks(fire(core, env, Timer::Activate))
}

fn decide(
    core: &mut Core,
    env: &Env<Limits>,
    number: u64,
    step: u64,
    decision: tasks::ProcedureDecision,
) -> List<procedures::Ask> {
    let read = core.tasks.procedure_offered(number);
    let routed = crate::routing::effect::procedure::apply(core, env, ReplyTo::new(REPLY), number, step, read, decision);
    let mut out = Queue::uncapped();
    crate::engine::hosts::emit(core, env, routed, &mut out);
    engine_procedure_asks(out)
}

fn message(number: u64, from: tasks::Party, kind: tasks::MessageKind, at: Wall) -> tasks::Word {
    tasks::Word {
        forced: false,
        each: false,
        number,
        from,
        kind,
        words: b"about the work".as_slice().into(),
        at,
        hits: 1,
        eligible: true,
        passed: None,
    }
}

fn send(core: &mut Core, env: &Env<Limits>, number: u64, word: tasks::Word) -> List<procedures::Ask> {
    asks(task(
        core,
        env,
        tasks::Event::Message {
            reply_to: ReplyTo::new(REPLY),
            project: 1,
            operation: tasks::Message { task: number, word },
        },
    ))
}

fn release(core: &mut Core, env: &Env<Limits>, number: u64) -> List<procedures::Ask> {
    asks(task(
        core,
        env,
        tasks::Event::Release {
            reply_to: ReplyTo::new(REPLY),
            by: PERSON,
            operation: tasks::Release { task: number, revision: None, again: None, message: None },
        },
    ))
}

#[test]
fn procedure_lifecycle_notices_name_the_phase_and_revision_at_each_transition() {
    use procedures::Ask::*;
    use tasks::{Active, Closing as ClosingPhase, Ending, Hold, Phase, Stage, Was};
    const TASK: u64 = 1;
    let (mut core, env) = world();
    let mut new = new_row(&core, TASK, PERIOD, None);
    new.executor = EXECUTOR;
    let mut notices = asks(make(&mut core, &env, PERSON, Box::new([new])));
    append(&mut notices, start(&mut core, &env));
    append(&mut notices, decide(&mut core, &env, TASK, 1, tasks::ProcedureDecision::new(StepEnd::Wait)));
    let word = message(91, PERSON, tasks::MessageKind::Words, env.wall);
    append(&mut notices, send(&mut core, &env, TASK, word.clone()));
    assert!(send(&mut core, &env, TASK, word.clone()).is_empty(), "a refused duplicate is not a message");
    append(&mut notices, asks(task(&mut core, &env, tasks::Event::HoldTask { task: TASK, why: Hold::Budget })));
    append(&mut notices, release(&mut core, &env, TASK));
    let reason = Box::<[u8]>::from(b"stop this work".as_slice());
    append(
        &mut notices,
        asks(task(
            &mut core,
            &env,
            tasks::Event::Cancel {
                reply_to: ReplyTo::new(REPLY),
                by: PERSON,
                operation: tasks::Cancel { task: TASK, reason: reason.clone(), grace: None, message: None },
            },
        )),
    );
    let [
        Made { context: made },
        Start { context: started, step: 1, .. },
        StepMade { task: TASK, step: 1, context: Some(stepped), .. },
        Messaged { context: messaged, word: heard },
        Held { context: held },
        Released { context: released },
        Closing { context: closing },
        Ended { context: ended },
    ] = notices.as_slice()
    else {
        panic!("one ask per transition, in order: {notices:?}")
    };
    assert_eq!(heard.as_ref(), &word);
    let ending = Ending::Cancelled { by: PERSON, at: env.wall, reason, result: None };
    let expected = [
        (made, Phase::Waiting, 0),
        (started, Phase::Active(Active::Due), 0),
        (stepped, Phase::Active(Active::Idle), 0),
        (messaged, Phase::Active(Active::Idle), 0),
        (held, Phase::Held { was: Was::Active(Active::Due), why: Hold::Budget, source: None }, 1),
        (released, Phase::Active(Active::Due), 1),
        (closing, Phase::Closing(ClosingPhase { stage: Stage::Delegates, ending: ending.clone() }), 1),
        (ended, Phase::Ended(ending), 1),
    ];
    for (context, phase, hold) in expected {
        assert_eq!((context.task, &context.phase, context.revisions.hold), (TASK, &phase, hold));
    }
}

#[test]
fn the_engine_coalesces_delegate_moves_and_step_made_covers_its_own_move() {
    const TASK: u64 = 1;
    const CHILD: u64 = 2;
    let (mut core, env) = world();
    let mut procedure = new_row(&core, TASK, PERIOD, None);
    procedure.executor = EXECUTOR;
    drop(make(&mut core, &env, PERSON, Box::new([procedure])));
    let started = start(&mut core, &env);
    let [procedures::Ask::Start { step: 1, .. }] = started.as_slice() else { panic!("first offer: {started:?}") };

    let child = new_row(&core, CHILD, tasks::Funder::Task(TASK), None);
    let decision = tasks::ProcedureDecision {
        card: None,
        batch: Box::new([child]),
        ..tasks::ProcedureDecision::new(StepEnd::Wait)
    };
    let asks = decide(&mut core, &env, TASK, 1, decision);
    let [procedures::Ask::StepMade { task: TASK, context: Some(context), .. }] = asks.as_slice() else {
        panic!("the step outcome alone covers the delegate becoming due: {asks:?}");
    };
    let [delegate] = context.delegates.as_ref() else { panic!("one live delegate") };
    assert_eq!((delegate.task, &delegate.phase), (CHILD, &tasks::Phase::Active(tasks::Active::Due)));

    // With no effects connectors, the close and settlement are sibling task
    // decisions of one engine decision. The next Start is a separate timer.
    let mut out = Queue::uncapped();
    crate::engine::core_event(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(REPLY),
            by: PERSON,
            operation: tasks::Cancel { task: CHILD, reason: Box::new([]), grace: None, message: None },
        }),
        &mut out,
    );
    let asks = engine_procedure_asks(out);
    let [procedures::Ask::Messaged { .. }, procedures::Ask::DelegateMoved { task: TASK, context }] = asks.as_slice()
    else {
        panic!("one final move after the result, with no Start in this decision: {asks:?}");
    };
    let mut expected = core.tasks.task_context(TASK).expect("live requester");
    expected.handed_down = core.handed_down(TASK);
    assert_eq!(context.as_ref(), expected.as_ref());
    assert!(context.delegates.is_empty());
    assert_eq!(context.ended_delegates.cancelled, 1);
    let started = start(&mut core, &env);
    let [procedures::Ask::Start { step: 2, context, .. }] = started.as_slice() else {
        panic!("second offer: {started:?}")
    };
    assert!(context.delegates.is_empty());

    let child = new_row(&core, 3, tasks::Funder::Task(TASK), None);
    let next = tasks::ProcedureDecision {
        card: None,
        batch: Box::new([child]),
        ..tasks::ProcedureDecision::new(StepEnd::Wait)
    };
    let made = decide(&mut core, &env, TASK, 2, next);
    let [procedures::Ask::StepMade { tasks, .. }] = made.as_slice() else { panic!("second step: {made:?}") };
    assert_eq!(tasks.as_ref(), &[3]);
    let mut out = Queue::uncapped();
    crate::engine::core_event(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(REPLY),
            by: PERSON,
            operation: tasks::Cancel { task: TASK, reason: Box::new([]), grace: None, message: None },
        }),
        &mut out,
    );
    let asks = engine_procedure_asks(out);
    let [procedures::Ask::Closing { .. }, procedures::Ask::Messaged { .. }, procedures::Ask::Ended { context }] =
        asks.as_slice()
    else {
        panic!("a procedure ending with its delegate needs no refresh: {asks:?}");
    };
    assert_eq!(context.task, TASK);
    assert!(core.tasks.task_context(TASK).is_none());
}

fn engine_procedure_asks(mut out: Queue<Request>) -> List<procedures::Ask> {
    let mut asks = List::uncapped();
    while let Some(request) = out.pop() {
        if let Request::Ask(connector, Ask::Procedures(ask)) = request {
            assert_eq!(connector, OWNER);
            asks.push(ask).expect("procedure fixture asks");
        }
    }
    asks
}

#[test]
fn a_procedures_placed_hold_notices_name_only_person_owners() {
    const PARENT: u64 = 1;
    const TASK: u64 = 2;
    const PERSON_NUMBER: u64 = 1;
    const PLACED: u64 = 7;
    let owners = [
        (tasks::Owner::Party { person: PERSON_NUMBER }, Some(PERSON_NUMBER)),
        (tasks::Owner::Task { task: PARENT }, None),
    ];
    for (owner, person) in owners {
        let (mut core, env) = world();
        let parent = new_row(&core, PARENT, PERIOD, None);
        drop(make(&mut core, &env, PERSON, Box::new([parent])));
        let mut procedure = new_row(&core, TASK, tasks::Funder::Task(PARENT), None);
        procedure.executor = EXECUTOR;
        drop(make(&mut core, &env, tasks::Party::Task(PARENT), Box::new([procedure])));
        let held = asks(task(
            &mut core,
            &env,
            tasks::Event::Place {
                reply_to: ReplyTo::new(REPLY),
                hold: tasks::PlacedHold {
                    number: PLACED,
                    project: 1,
                    owner,
                    scope: tasks::Scope::Subtree { task: TASK },
                    mode: tasks::Mode::Stop,
                    reason: b"stop this subtree".as_slice().into(),
                    revision: 1,
                    placed_at: 0,
                    lifted: false,
                    exempt: Box::new([]),
                },
            },
        ));
        let [procedures::Ask::Held { context }] = held.as_slice() else { panic!("placed by {owner:?}: {held:?}") };
        assert_eq!((context.task, context.placed, context.placed_person), (TASK, Some(PLACED), person));

        let released = release(&mut core, &env, TASK);
        let [procedures::Ask::Released { context }] = released.as_slice() else { panic!("released: {released:?}") };
        assert_eq!((context.task, context.placed, context.placed_person), (TASK, None, None));
    }
}

#[test]
fn a_procedure_step_names_two_children_and_its_question_before_their_notices() {
    const TASK: u64 = 2;
    const PARENT: u64 = 1;
    const CHILDREN: [u64; 2] = [3, 4];
    const QUESTION: u64 = 101;
    let (mut core, env) = world();
    let parent = new_row(&core, PARENT, PERIOD, None);
    drop(make(&mut core, &env, PERSON, Box::new([parent])));
    let mut procedure = new_row(&core, TASK, tasks::Funder::Task(PARENT), None);
    procedure.executor = EXECUTOR;
    procedure.authority.budget.spend = 50;
    procedure.numbers.budget = 50;
    drop(make(&mut core, &env, tasks::Party::Task(PARENT), Box::new([procedure])));
    let first = start(&mut core, &env);
    let [procedures::Ask::Start { step: 1, .. }] = first.as_slice() else { panic!("first procedure offer: {first:?}") };
    let [first_child, second_child] = CHILDREN;
    let mut first_child = new_row(&core, first_child, tasks::Funder::Task(TASK), None);
    first_child.executor = EXECUTOR;
    let mut second_child = new_row(&core, second_child, tasks::Funder::Task(TASK), None);
    second_child.executor = EXECUTOR;
    let batch = [first_child, second_child];
    let decision = tasks::ProcedureDecision {
        card: None,
        batch: Box::new(batch),
        messages: Box::new([tasks::ProcedureMessage::ordinary(tasks::Message {
            task: PARENT,
            word: message(QUESTION, tasks::Party::Task(TASK), tasks::MessageKind::Question, env.wall),
        })]),
        ..tasks::ProcedureDecision::new(StepEnd::Wait)
    };
    let notices = decide(&mut core, &env, TASK, 1, decision);
    let [
        procedures::Ask::StepMade { task: TASK, step: 1, first: Some(3), tasks, questions, revisions, .. },
        procedures::Ask::Made { context: first },
        procedures::Ask::Made { context: second },
    ] = notices.as_slice()
    else {
        panic!("the step outcome precedes both made notices: {notices:?}")
    };
    assert_eq!(tasks.as_ref(), &CHILDREN);
    assert_eq!([first.task, second.task], CHILDREN);
    assert_eq!(revisions.as_ref(), &[(3, 0), (4, 0)]);
    assert_eq!(
        questions.as_ref(),
        &[ops::QuestionContext {
            number: QUESTION,
            asked: tasks::Party::Task(PARENT),
            answerer: tasks::Party::Task(PARENT),
        }]
    );
}

#[test]
fn a_procedure_step_names_only_new_agents_without_an_account_in_batch_order() {
    use crate::tests::runs::run_choice::{account, granted, host, placement_fleet};
    const TASK: u64 = 1;
    const AGENT_HIGH: u64 = 5;
    const AGENT_LOW: u64 = 2;
    const PROCEDURE: u64 = 3;
    const PERSON_TASK: u64 = 4;
    const CHILDREN: [u64; 4] = [AGENT_HIGH, PROCEDURE, PERSON_TASK, AGENT_LOW];
    for limited in [false, true] {
        let (mut core, mut env) = world();
        admit_person_reports(&mut env.limits);
        if limited {
            core.fleet = placement_fleet(&core, &env.limits);
            host(&mut core, &env.limits, Token::new(7), &[b"scripted"]);
            account(&mut core, &env.limits, accounts::Event::Want);
            granted(&mut core, &env.limits, 1);
            account(&mut core, &env.limits, accounts::Event::Limited { account: 1, reset: None });
        } else {
            core.accounts =
                accounts::Domain::new(&env.limits.accounts, core.settings.configured().llm_providers.clone());
        }
        let mut parent = new_row(&core, TASK, PERIOD, None);
        parent.executor = EXECUTOR;
        drop(make(&mut core, &env, PERSON, Box::new([parent])));
        let offered = start(&mut core, &env);
        let [procedures::Ask::Start { step: 1, .. }] = offered.as_slice() else { panic!("first offer: {offered:?}") };
        let mut batch = CHILDREN.map(|number| new_row(&core, number, tasks::Funder::Task(TASK), None));
        batch[1].executor = EXECUTOR;
        batch[2].executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
        batch[2].contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
        let decision = tasks::ProcedureDecision {
            card: None,
            batch: Box::new(batch),
            ..tasks::ProcedureDecision::new(StepEnd::Wait)
        };
        let notices = decide(&mut core, &env, TASK, 1, decision);
        let [procedures::Ask::StepMade { tasks, no_account, .. }, procedures::Ask::Made { .. }] = notices.as_slice()
        else {
            panic!("the step made the batch: {notices:?}");
        };
        assert_eq!(tasks.as_ref(), &CHILDREN);
        if limited {
            assert_eq!(
                core.run_choice(AGENT_HIGH),
                Err(RunWait::Account {
                    account: Some(0),
                    source: Some(1),
                    why: accounts::WaitWhy::Source(accounts::State::Limited { until: None }),
                }),
            );
            assert!(no_account.is_empty(), "a named but limited account does not count: {no_account:?}");
        } else {
            assert_eq!(no_account.as_ref(), &[AGENT_HIGH, AGENT_LOW]);
        }
    }
}

#[test]
fn procedure_start_carries_its_tree_and_inbox_facts_as_offered() {
    const GOAL: u64 = 1;
    const DEPENDENCY: u64 = 2;
    const CHANGE: u64 = 3;
    const AGENT: u64 = 4;
    const JOB: u64 = 5;
    const GOAL_DESCENDANTS: u32 = 4; // The dependency, the change, and the change's two delegates.
    const MESSAGE: u64 = 99;
    let (mut core, mut env) = world();
    core.tasks.set_kept_starts(Box::new([tasks::KeptStart { connector: OWNER.0, code: CODE }]));
    let mut goal = new_row(&core, GOAL, PERIOD, Some(4));
    goal.flags.ended_by = GOAL_END;
    let goal_words = goal.spec.words.clone();
    let goal_allotment = goal.authority.delegation.tasks;
    drop(make(&mut core, &env, PERSON, Box::new([goal])));
    let mut change = new_row(&core, CHANGE, tasks::Funder::Task(GOAL), None);
    change.authority.budget.spend = 80;
    change.numbers.budget = 80;
    change.dependencies = Box::new([DEPENDENCY]);
    change.executor = EXECUTOR;
    change.contract = tasks::Contract::Change { connector: OWNER.0, kind: 1, words: 64, choices: Box::new([]) };
    let allotment = change.authority.delegation.tasks;
    let dependency = new_row(&core, DEPENDENCY, tasks::Funder::Task(GOAL), None);
    drop(make(&mut core, &env, tasks::Party::Task(GOAL), Box::new([dependency, change])));
    let first = start(&mut core, &env);
    let [procedures::Ask::Start { step: 1, .. }] = first.as_slice() else { panic!("first procedure offer: {first:?}") };

    let agent = new_row(&core, AGENT, tasks::Funder::Task(CHANGE), None);
    let mut job = new_row(&core, JOB, tasks::Funder::Task(CHANGE), None);
    job.executor = tasks::Executor::Job { kind: 7 };
    job.spec.words = Box::new([]);
    job.spec.job =
        Some(Box::new(tasks::JobSpec { bytes: Box::new([1]), deadline: Duration::from_secs(60), worker: None }));
    job.contract = tasks::Contract::Job { bytes: 32 };
    let decision = tasks::ProcedureDecision {
        card: None,
        started_from: Box::new([DEPENDENCY]),
        batch: Box::new([agent, job]),
        ..tasks::ProcedureDecision::new(StepEnd::Wait)
    };
    let made = decide(&mut core, &env, CHANGE, 1, decision);
    let [procedures::Ask::StepMade { .. }] = made.as_slice() else { panic!("admitted delegate batch: {made:?}") };
    drop(task(&mut core, &env, tasks::Event::HoldTask { task: AGENT, why: tasks::Hold::Budget }));
    drop(task(&mut core, &env, tasks::Event::HoldTask { task: CHANGE, why: tasks::Hold::Budget }));
    let subscription =
        tasks::Subscription { number: 6, kind: tasks::SubscriptionKind::Topic { connector: OWNER.0, topic: 8 } };
    drop(task(
        &mut core,
        &env,
        tasks::Event::SubscribeTopic { reply_to: ReplyTo::new(REPLY), task: CHANGE, subscription },
    ));
    env.wall = Wall::from_nanos(29);
    drop(send(
        &mut core,
        &env,
        CHANGE,
        message(MESSAGE, tasks::Party::Task(GOAL), tasks::MessageKind::Words, env.wall),
    ));
    drop(release(&mut core, &env, CHANGE));
    let offered = start(&mut core, &env);
    let [procedures::Ask::Start { context, step: 2, .. }] = offered.as_slice() else {
        panic!("change's next offer: {offered:?}")
    };

    assert_eq!((context.task, context.root, context.depth), (CHANGE, GOAL, 1));
    assert_eq!(
        context.goal,
        Some(ops::GoalContext {
            task: GOAL,
            words: goal_words,
            executor: ExecutorKind::Agent,
            ended_by: GOAL_END,
            phase: core.tasks.task(GOAL).unwrap().phase.clone(),
            parked_result: None,
            closer: None,
            tasks_left: goal_allotment.checked_sub(GOAL_DESCENDANTS).unwrap(),
            ended_delegates: tasks::Endings::ZERO,
        })
    );
    assert_eq!((context.revisions.hold, context.placed, context.due_reason), (1, None, tasks::Why::Released));
    assert_eq!(context.procedure_offered, Some(MESSAGE));
    assert!(context.procedure_pending);
    assert_eq!((context.phase_since, context.last_activity), (env.wall, env.wall));
    let [agent, job] = context.delegates.as_ref() else { panic!("the two delegates") };
    assert_eq!(
        (agent.task, agent.executor, &agent.contract),
        (AGENT, tasks::Executor::Agent { charter: 1 }, &tasks::Contract::Report { words: 64 })
    );
    let tasks::Phase::Held { why: tasks::Hold::Budget, .. } = agent.phase else { panic!("held agent: {agent:?}") };
    assert_eq!(
        (job.task, job.executor, &job.contract, &job.phase),
        (
            JOB,
            tasks::Executor::Job { kind: 7 },
            &tasks::Contract::Job { bytes: 32 },
            &tasks::Phase::Active(tasks::Active::Due)
        )
    );
    assert_eq!(context.ended_delegates, tasks::Endings::ZERO);
    assert_eq!(context.dependencies.as_ref(), &[DEPENDENCY]);
    assert_eq!(context.started_from.as_ref(), &[DEPENDENCY]);
    assert_eq!(context.pending.as_ref(), &[DEPENDENCY]);
    assert_eq!(context.tasks_left, allotment.checked_sub(2).unwrap());
    assert_eq!(context.subscriptions.as_ref(), &[subscription]);
}

#[test]
fn the_next_procedure_offer_carries_its_delegates_amended_spec() {
    const TASK: u64 = 1;
    const CHILD: u64 = 2;
    const AMENDMENT: u64 = 98;
    const WAKE: u64 = 99;
    const PARAMETER: tasks::Parameter = tasks::Parameter::Number { name: 7, value: 42 };
    const WORDS: &[u8] = b"Initial work";
    const AMENDED_WORDS: &[u8] = b"Revised work";
    let (mut core, env) = world();
    let mut procedure = new_row(&core, TASK, PERIOD, None);
    procedure.executor = EXECUTOR;
    drop(make(&mut core, &env, PERSON, Box::new([procedure])));
    drop(start(&mut core, &env));

    let mut child = new_row(&core, CHILD, tasks::Funder::Task(TASK), None);
    child.spec.words = WORDS.into();
    child.spec.parameters = Box::new([PARAMETER]);
    let mut amended = child.spec.clone();
    amended.words = AMENDED_WORDS.into();
    let mut first = tasks::ProcedureDecision::new(StepEnd::Wait);
    first.batch = Box::new([child]);
    drop(decide(&mut core, &env, TASK, 1, first));
    drop(task(
        &mut core,
        &env,
        tasks::Event::Amend {
            reads_project: false,
            reply_to: ReplyTo::new(REPLY),
            by: tasks::Party::Task(TASK),
            places: Box::new([]),
            operation: tasks::Amend {
                funder: None,
                task: CHILD,
                message: AMENDMENT,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    spec: Some(amended),
                    ..fixtures::unchanged(b"revise the delegate's work")
                }),
            },
        },
    ));
    drop(send(&mut core, &env, TASK, message(WAKE, PERSON, tasks::MessageKind::Words, env.wall)));
    let offered = start(&mut core, &env);
    let [procedures::Ask::Start { context, step: 2, .. }] = offered.as_slice() else {
        panic!("procedure's second offer: {offered:?}")
    };
    let [delegate] = context.delegates.as_ref() else { panic!("the procedure's only delegate") };
    assert_eq!(
        (delegate.task, delegate.spec.words.as_ref(), delegate.spec.parameters.as_ref(), delegate.revisions.spec),
        (CHILD, AMENDED_WORDS, &[PARAMETER][..], 1)
    );
}
