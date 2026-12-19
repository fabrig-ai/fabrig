//! Connector task snapshots preserve what the decision finds in the tasks child.
use super::*;
use contract::requests::{self, ApplicationScope};

const ROOT: u64 = 1;
const CHILD: u64 = 2;
const GRANDCHILD: u64 = 3;
const REQUESTER: u64 = 2;
const PERSON: tasks::Party = tasks::Party::Person(REQUESTER);
const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: 2, code: 1 };
const TO: Token = Token::new(40);

fn make_member(core: &mut Core, limits: &Limits, requester: tasks::Party, member: tasks::New) {
    let number = member.number;
    fixtures::make_batch(core, limits, requester, Box::new([member]));
    assert!(core.tasks.task(number).is_some(), "made task {number}");
}

pub(super) fn recipe(
    name: &[u8],
    executor: tasks::RecipeExecutor,
    delegates: Box<[tasks::recipes::Edge]>,
) -> tasks::Recipe {
    tasks::Recipe {
        name: name.into(),
        template: tasks::RecipeTemplate {
            executor,
            contract: tasks::Contract::Report { words: 64 },
            shallower: 1,
            budget: tasks::TemplateBudget::Given,
            deadline: tasks::TemplateDeadline::Given,
            tracked: None,
            flags: tasks::Flags::PLAIN,
            label: 0,
            grace: None,
            llm: None,
            resources: Box::new([]),
            wake: None,
        },
        delegates,
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([]),
    }
}

#[test]
fn lineage_names_requesters_and_their_work_nearest_first() {
    let (mut core, limits) = tree_core();
    core.tasks.set_kept_starts(Box::new([tasks::KeptStart { connector: 2, code: 1 }]));
    let mut root = new_row(&core, ROOT, PERIOD, None);
    let mut child = new_row(&core, CHILD, tasks::Funder::Task(ROOT), None);
    let mut grandchild = new_row(&core, GRANDCHILD, tasks::Funder::Task(CHILD), None);
    child.executor = PROCEDURE;
    child.authority.budget.spend = 20;
    child.numbers.budget = 20;
    child.authority.delegation.depth = root.authority.delegation.depth.checked_sub(1).unwrap();
    grandchild.authority.delegation.depth = child.authority.delegation.depth.checked_sub(1).unwrap();
    root.recipe = Some(b"root".as_slice().into());
    child.recipe = Some(b"middle".as_slice().into());
    grandchild.recipe = Some(b"leaf".as_slice().into());
    let agent = tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1));
    let procedure = tasks::RecipeExecutor::Procedure { connector: 2, code: 1 };
    root.recipes = Some(Box::new(tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: Box::new([]),
        source: b"example work".as_slice().into(),
        revision: 8,
        parameters: Box::new([]),
        recipes: Box::new([
            recipe(
                b"root",
                agent.clone(),
                Box::new([tasks::recipes::Edge { recipe: b"middle".as_slice().into(), at_most: Some(1) }]),
            ),
            recipe(
                b"middle",
                procedure,
                Box::new([tasks::recipes::Edge { recipe: b"leaf".as_slice().into(), at_most: Some(1) }]),
            ),
            recipe(b"leaf", agent, Box::new([])),
        ]),
    }));
    make_member(&mut core, &limits, PERSON, root);
    make_member(&mut core, &limits, tasks::Party::Task(ROOT), child);
    make_member(&mut core, &limits, tasks::Party::Task(CHILD), grandchild);

    let context = core.tasks.run_context(GRANDCHILD).expect("grandchild");
    let work = ops::WorkBinding {
        name: b"sample".as_slice().into(),
        revision: 8,
        recipe: Some(b"root".as_slice().into()),
        charters: 0,
    };
    assert_eq!(
        context.lineage.as_ref(),
        &[
            ops::AncestorContext {
                task: CHILD,
                executor: PROCEDURE,
                contract: tasks::Contract::Report { words: 64 },
                requester: tasks::Party::Task(ROOT),
                flags: tasks::Flags::PLAIN,
                work: Some(ops::WorkBinding { recipe: Some(b"middle".as_slice().into()), ..work.clone() })
            },
            ops::AncestorContext {
                task: ROOT,
                executor: tasks::Executor::Agent { charter: 1 },
                contract: tasks::Contract::Report { words: 64 },
                requester: PERSON,
                flags: tasks::Flags::PLAIN,
                work: Some(work)
            },
        ]
    );
    assert!(core.tasks.run_context(ROOT).expect("root").lineage.is_empty());
}

#[test]
fn context_carries_creation_facts_and_the_requester_words_position() {
    const CREATED: Wall = Wall::from_nanos(12);
    const MESSAGED: Wall = Wall::from_nanos(23);
    const MESSAGE: u64 = 1;
    let (mut core, limits) = tree_core();
    let flags = tasks::Flags { listed: true, ..tasks::Flags::PLAIN };
    let mut member = new_row(&core, ROOT, PERIOD, None);
    member.flags = flags;
    fixtures::make_batch_at(&mut core, &limits, PERSON, Box::new([member]), CREATED);
    let word = tasks::Word {
        forced: false,
        each: false,
        number: MESSAGE,
        from: PERSON,
        kind: tasks::MessageKind::Words,
        words: b"a word from the requester".as_slice().into(),
        at: MESSAGED,
        hits: 1,
        eligible: true,
        passed: None,
    };
    let env = Env { limits, now: Time::ZERO, wall: MESSAGED };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Message {
            reply_to: ReplyTo::new(TO),
            project: 1,
            operation: tasks::Message { task: ROOT, word },
        }),
    );
    let mut position = None;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Activity(row))))) = request
            && row.task == ROOT
            && let tasks::Line::Words { message: MESSAGE, .. } = row.line
        {
            position = Some(row.position);
        }
    }
    let context = core.tasks.task_context(ROOT).expect("live task");
    assert_eq!(
        (context.activity, context.created_at, context.flags),
        (position.expect("stored requester word"), CREATED, flags),
    );
}

#[test]
fn the_person_chat_is_named_through_its_delegate_tree() {
    let (mut core, limits) = tree_core();
    let mut chat = new_row(&core, ROOT, PERIOD, None);
    chat.flags.conversation = true;
    let child = new_row(&core, CHILD, tasks::Funder::Task(ROOT), None);
    let grandchild = new_row(&core, GRANDCHILD, tasks::Funder::Task(CHILD), None);
    let unrelated = new_row(&core, 4, PERIOD, None);
    make_member(&mut core, &limits, PERSON, chat);
    make_member(&mut core, &limits, tasks::Party::Task(ROOT), child);
    make_member(&mut core, &limits, tasks::Party::Task(CHILD), grandchild);
    make_member(&mut core, &limits, PERSON, unrelated);
    let expected = Some(ops::ChatContext { task: ROOT, requester: PERSON });
    assert_eq!(core.tasks.run_context(CHILD).expect("child").served_chat, expected);
    assert_eq!(core.tasks.run_context(GRANDCHILD).expect("grandchild").served_chat, expected);
    assert_eq!(core.tasks.run_context(4).expect("task outside the chat").served_chat, None);
}

pub(super) fn message(
    core: &mut Core,
    limits: &Limits,
    task: u64,
    from: tasks::Party,
    kind: tasks::MessageKind,
    words: &[u8],
) {
    send_task(
        core,
        limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(TO),
            project: 1,
            operation: tasks::Message {
                task,
                word: tasks::Word {
                    forced: false,
                    each: false,
                    number: 1,
                    from,
                    kind,
                    words: words.into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    passed: None,
                },
            },
        },
    );
}

#[test]
fn the_tracked_task_context_reflects_its_question_to_its_requester() {
    let (mut core, limits) = tree_core();
    let root = new_row(&core, ROOT, PERIOD, None);
    let goal = new_row(&core, CHILD, tasks::Funder::Task(ROOT), Some(3));
    make_member(&mut core, &limits, PERSON, root);
    make_member(&mut core, &limits, tasks::Party::Task(ROOT), goal);
    let context = core.tasks.run_context(CHILD).expect("tracked task before asking");
    assert_eq!((context.tracked, context.asked_requester), (Some(3), false));

    message(&mut core, &limits, ROOT, tasks::Party::Task(CHILD), tasks::MessageKind::Question, b"May I proceed?");
    let context = core.tasks.run_context(CHILD).expect("tracked task after asking");
    assert_eq!((context.tracked, context.asked_requester), (Some(3), true));
}

pub(super) fn claim(core: &mut Core, limits: &Limits, attempt: u64) {
    claim_task(core, limits, ROOT, attempt);
}

fn claim_task(core: &mut Core, limits: &Limits, task: u64, attempt: u64) {
    let reasons = core.tasks.run_context(task).expect("task about to be claimed").reasons;
    send_task(core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(TO), task });
    send_task(
        core,
        limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            reply_to: ReplyTo::new(TO),
            task,
            attempt,
            budget: 10,
            session_end: None,
            resumed: false,
            account: None,
            writes: Box::new([]),
            reasons,
            offered: tasks::Reasons::ALL,
        },
    );
    assert_eq!(core.tasks.task(task).expect("task").phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
}

fn end(core: &mut Core, limits: &Limits, attempt: u64, end: tasks::End) {
    send_task(core, limits, tasks::Event::Started { task: ROOT, attempt });
    let event = activation(core, limits, attempt, end, 0);
    send_task(core, limits, event);
}

pub(super) fn activation(core: &mut Core, limits: &Limits, attempt: u64, end: tasks::End, spent: u64) -> tasks::Event {
    let context = core.tasks.run_context(ROOT).expect("running task");
    if let Some(word) = context.inbox.last() {
        send_task(
            core,
            limits,
            tasks::Event::Turn {
                reply_to: ReplyTo::new(TO),
                task: ROOT,
                attempt,
                turn: 1,
                read: Some(word.number),
                offered: Some(word.number),
                outstanding: Box::new([word.number]),
                holding_offers: Box::new([]),
                refused: Box::new([]),
                cumulative: 0,
            },
        );
        send_task(
            core,
            limits,
            tasks::Event::RecordWords { reply_to: ReplyTo::new(TO), task: ROOT, messages: Box::new([word.number]) },
        );
    }
    tasks::Event::Activation {
        reads_project: false,
        reply_to: ReplyTo::new(TO),
        task: ROOT,
        attempt,
        end,
        saved: None,
        cause: tasks::Cause::Priced { cumulative: spent },
        stopped: jig_domain_tasks::RunStop::empty(),
    }
}

fn closable_goal(core: &mut Core) -> tasks::New {
    const PRIORITY: u32 = 3;
    closable_task(core, Some(PRIORITY))
}

pub(super) const CLOSER_START: tasks::KeptStart = tasks::KeptStart { connector: 2, code: 1 };

pub(super) fn closable_task(core: &mut Core, tracked: Option<u32>) -> tasks::New {
    core.tasks.set_kept_starts(Box::new([CLOSER_START]));
    let mut task = new_row(core, ROOT, PERIOD, tracked);
    task.flags.ended_by =
        tasks::EndedBy::Closer(tasks::Closer { connector: CLOSER_START.connector, code: CLOSER_START.code });
    task
}

#[test]
fn the_closer_sees_the_goals_claim_then_its_parked_report() {
    let (mut core, limits) = tree_core();
    let goal = closable_goal(&mut core);
    make_member(&mut core, &limits, PERSON, goal);
    claim(&mut core, &limits, 1);
    end(&mut core, &limits, 1, tasks::End::Parked);
    send_task(&mut core, &limits, tasks::Event::CloserBatch { task: ROOT, number: CHILD });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: ReplyTo::new(TO),
            task: CHILD,
            step: 1,
            read: None,
            decision: tasks::ProcedureDecision::new(StepEnd::Wait),
        },
    );
    message(&mut core, &limits, ROOT, PERSON, tasks::MessageKind::Words, b"Please finish.");
    claim(&mut core, &limits, 2);
    let context = core.tasks.run_context(CHILD).expect("live closer");
    let goal = context.goal.expect("tracked goal");
    assert_eq!(
        (goal.task, goal.phase, goal.parked_result),
        (ROOT, tasks::Phase::Active(tasks::Active::Claimed { attempt: 2 }), None)
    );
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"Work complete.".as_slice().into() };
    end(&mut core, &limits, 2, tasks::End::Finished { result: result.clone(), cancel_delegates: false });

    let context = core.tasks.run_context(CHILD).expect("closer after the finish");
    let goal = context.goal.expect("tracked goal");
    assert_eq!(
        (goal.task, goal.phase, goal.parked_result),
        (ROOT, tasks::Phase::Active(tasks::Active::Idle), Some(result))
    );
}

#[test]
fn a_closer_sees_the_goals_recipe_and_bound_charters() {
    const BOUND: u64 = 2;
    const RECIPE: &[u8] = b"start";
    const WAY: &[u8] = b"sample";
    const RECIPES: u64 = 8;
    const ATTEMPT: u64 = 1;
    let (mut core, limits) = tree_core();
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let set = project_charters::set(BOUND);
    drop(step(&mut core, &env, CoreEvent::Application(application::In::Charters { set, followers: Box::new([]) })));
    let mut goal = closable_goal(&mut core);
    goal.recipe = Some(RECIPE.into());
    let mut start = recipe(RECIPE, tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)), Box::new([]));
    start.template.flags = goal.flags;
    start.template.tracked = goal.tracked;
    goal.recipes = Some(Box::new(tasks::Recipes {
        origin: None,
        name: WAY.into(),
        shown: Box::new([]),
        source: b"closable work".as_slice().into(),
        revision: RECIPES,
        parameters: Box::new([]),
        recipes: Box::new([start]),
    }));
    make_member(&mut core, &limits, PERSON, goal);
    claim(&mut core, &limits, ATTEMPT);
    end(&mut core, &limits, ATTEMPT, tasks::End::Parked);
    send_task(&mut core, &limits, tasks::Event::CloserBatch { task: ROOT, number: CHILD });

    let context = core.tasks.run_context(CHILD).expect("live closer");
    let [ancestor] = context.lineage.as_ref() else { panic!("expected one ancestor: {:?}", context.lineage) };
    assert_eq!(ancestor.task, ROOT);
    assert_eq!(
        ancestor.work,
        Some(ops::WorkBinding { name: WAY.into(), revision: RECIPES, recipe: Some(RECIPE.into()), charters: BOUND })
    );
}

fn cancel_delegate(core: &mut Core, limits: &Limits, number: u64) {
    send_task(
        core,
        limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(TO),
            by: tasks::Party::Task(ROOT),
            operation: tasks::Cancel { task: number, reason: Box::new([]), grace: None, message: None },
        },
    );
}

fn settle_delegate(core: &mut Core, limits: &Limits, number: u64) {
    send_task(core, limits, tasks::Event::EffectsSettled { task: number });
    send_task(core, limits, tasks::Event::Settled { task: number });
}

#[test]
fn the_closer_sees_its_goals_remaining_delegation_room() {
    const CLOSER: u64 = 4;
    const ALLOTMENT: u32 = 8;
    const MADE: u32 = 3; // Two delegates and the closer itself.
    const ATTEMPT: u64 = 1;
    let (mut core, limits) = tree_core();
    let mut goal = closable_goal(&mut core);
    goal.authority.delegation.tasks = ALLOTMENT;
    make_member(&mut core, &limits, PERSON, goal);
    for number in [CHILD, GRANDCHILD] {
        let mut member = new_row(&core, number, tasks::Funder::Task(ROOT), None);
        member.authority.delegation.tasks = ALLOTMENT;
        make_member(&mut core, &limits, tasks::Party::Task(ROOT), member);
        cancel_delegate(&mut core, &limits, number);
        settle_delegate(&mut core, &limits, number);
    }
    claim(&mut core, &limits, ATTEMPT);
    end(&mut core, &limits, ATTEMPT, tasks::End::Parked);
    send_task(&mut core, &limits, tasks::Event::CloserBatch { task: ROOT, number: CLOSER });

    let context = core.tasks.run_context(CLOSER).expect("live closer");
    let goal = context.goal.expect("closer's tracked goal");
    let room = ALLOTMENT.checked_sub(MADE).expect("fixture allotment covers two delegates and a closer");
    assert_eq!((goal.task, goal.tasks_left, context.tasks_left), (ROOT, room, ALLOTMENT));
    assert_eq!(core.tasks.delegation(ROOT).expect("goal's delegation").tasks_left, room);
}

#[test]
fn a_gatherings_closer_sees_all_three_delegate_endings() {
    const DONE: u64 = 2;
    const FAILED: u64 = 3;
    const CANCELLED: u64 = 4;
    const CLOSER: u64 = 5;
    const STEP: u64 = 1;
    const COUNTS: tasks::Endings = tasks::Endings { done: 1, failed: 1, cancelled: 1 };
    let (mut core, limits) = tree_core();
    let mut gathering = closable_goal(&mut core);
    gathering.executor = tasks::Executor::Procedure { connector: RECURRING, code: GATHERING };
    gathering.flags.listed = true;
    let (executor, flags) = (gathering.executor, gathering.flags);
    make_member(&mut core, &limits, PERSON, gathering);
    let mut done = new_row(&core, DONE, tasks::Funder::Task(ROOT), None);
    done.executor = PROCEDURE;
    let failed = new_row(&core, FAILED, tasks::Funder::Task(ROOT), None);
    let cancelled = new_row(&core, CANCELLED, tasks::Funder::Task(ROOT), None);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: true,
            maker: Some(REQUESTER),
            places: Box::new([]),
            reply_to: ReplyTo::new(TO),
            creator: tasks::Party::Task(ROOT),
            batch: Box::new([done, failed, cancelled]),
        },
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: ReplyTo::new(TO),
            task: DONE,
            step: STEP,
            read: None,
            decision: tasks::ProcedureDecision::new(StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: Box::new([]),
            })),
        },
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::Fail {
            reply_to: ReplyTo::new(TO),
            by: tasks::Party::Task(ROOT),
            operation: tasks::Fail { task: FAILED, reason: b"delegate failed".as_slice().into() },
        },
    );
    cancel_delegate(&mut core, &limits, CANCELLED);
    for number in [DONE, FAILED, CANCELLED] {
        settle_delegate(&mut core, &limits, number);
    }
    send_task(&mut core, &limits, tasks::Event::Conclude { reply_to: ReplyTo::new(TO), by: REQUESTER, task: ROOT });
    send_task(&mut core, &limits, tasks::Event::CloserBatch { task: ROOT, number: CLOSER });

    let context = core.tasks.run_context(CLOSER).expect("live closer");
    let [ancestor] = context.lineage.as_ref() else { panic!("the gathering is the closer's only ancestor") };
    assert_eq!((ancestor.task, ancestor.executor, ancestor.flags), (ROOT, executor, flags));
    let goal = context.goal.expect("the gathering is its own closer's goal");
    assert_eq!((goal.task, goal.ended_delegates), (ROOT, COUNTS));
}

#[test]
fn a_party_application_request_names_a_task_the_party_cannot_see() {
    let (mut core, mut limits) = tree_core();
    admit_person_reports(&mut limits);
    core.lifecycle.set_opened_for_test(true);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut hidden = new_row(&core, ROOT, PERIOD, None);
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(2));
    hidden.executor = executor;
    hidden.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    make_member(&mut core, &limits, PERSON, hidden);
    let identity = core.people.identity(1).expect("fixture party").clone();
    let mut out = Queue::uncapped();
    for event in [
        people::Event::Roles { project: 1, holdings: Box::new([]) },
        people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(TO),
            person: 1,
            sign_in: 9,
            identity,
            kind: people::Kind::Person,
        },
    ] {
        people::step(&mut core.people, &env.with(limits.people), event, &mut out);
    }
    let mut chips = List::with_capacity(1);
    chips.push(ROOT).unwrap();
    assert_eq!(
        make(&core, &limits, 1, &Subject::Chips { tasks: chips }, &window(), env.wall),
        Err(Missing::NotAllowed)
    );

    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(TO), sign_in: 9, key: [2; 16] },
                ApplicationScope::Own,
                ops::Op::Application { connector: 1, digest: [3; 32] },
            )),
            carrying: Some(Carrying::Application { owner: TO, carried: None, named_tasks: Box::new([ROOT]) }),
            models: Box::new([]),
        },
    );
    let mut seen = false;
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Requests(requests::Ask::Decide { named_tasks, .. }),
        )) = output
        {
            let [named] = named_tasks.as_ref() else { panic!("one named task: {named_tasks:?}") };
            assert_eq!(named.task, ROOT);
            let context = named.context.as_ref().expect("live person task facts");
            assert_eq!((context.task, context.executor, context.requester), (ROOT, executor, PERSON));
            assert!(!seen, "one connector decision");
            seen = true;
        }
    }
    assert!(seen, "admitted own-scope request reached its connector");
}

const RAISED: &[u8] = b"a\nb";
const RESULT_WORDS: &[u8] = b"Done.";

fn raised_delegate(core: &mut Core, limits: &Limits, executor: tasks::Executor, contract: tasks::Contract) {
    let mut parent = new_row(core, ROOT, PERIOD, None);
    parent.wake.results = tasks::ResultsWake::Never;
    make_member(core, limits, PERSON, parent);
    let mut child = new_row(core, CHILD, tasks::Funder::Task(ROOT), None);
    child.executor = executor;
    child.contract = contract;
    make_member(core, limits, tasks::Party::Task(ROOT), child);
}

fn assert_raised_delivery(core: &mut Core, limits: &Limits, result: tasks::TaskResult) {
    send_task(core, limits, tasks::Event::EffectsSettled { task: CHILD });
    let env = Env { limits: *limits, now: Time::ZERO, wall: Wall::EPOCH };
    let mut out = step(core, &env, CoreEvent::Tasks(tasks::Event::Settled { task: CHILD }));
    let mut ended = None;
    let mut requester = None;
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ended(row))))) = output {
            assert!(ended.replace(row).is_none());
        } else if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = output
            && row.number == ROOT
        {
            requester = Some(row);
        }
    }
    let kept = ended.expect("saved an ended task");
    assert_eq!(kept.number, CHILD);
    assert_eq!(kept.phase, tasks::Phase::Ended(tasks::Ending::Done(result)));
    let before = core.tasks.task(ROOT).expect("requester remains live").clone();
    let [word] = before.inbox.as_ref() else { panic!("one result message: {:?}", before.inbox) };
    assert_eq!(word.from, tasks::Party::Task(CHILD));
    let tasks::MessageKind::Result(_) = word.kind else { panic!("the delegate's end arrives as its result") };
    assert_eq!(word.words.as_ref(), RESULT_WORDS);
    assert_eq!(word.raised(), RAISED);
    assert_eq!(
        requester.expect("the requester's row saved in the step that ended its delegate").inbox,
        before.inbox,
        "the end and the result are one step's writes"
    );
    fixtures::restore(core, limits, Box::new([before.clone()]));
    assert_eq!(core.tasks.task(ROOT).expect("restored requester").inbox, before.inbox);
}

#[test]
fn a_delegate_agent_report_keeps_raised_lines_in_its_requesters_result() {
    const ATTEMPT: u64 = 1;
    let (mut core, limits) = tree_core();
    raised_delegate(&mut core, &limits, tasks::Executor::Agent { charter: 1 }, tasks::Contract::Report { words: 16 });
    claim_task(&mut core, &limits, CHILD, ATTEMPT);
    send_task(&mut core, &limits, tasks::Event::Started { task: CHILD, attempt: ATTEMPT });
    let result = tasks::TaskResult::Report { words: RESULT_WORDS.into(), raised: RAISED.into() };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(TO),
            task: CHILD,
            attempt: ATTEMPT,
            end: tasks::End::Finished { result: result.clone(), cancel_delegates: false },
            saved: None,
            cause: tasks::Cause::Priced { cumulative: 0 },
            stopped: tasks::RunStop::empty(),
        },
    );
    assert_raised_delivery(&mut core, &limits, result);
}

#[test]
fn a_delegate_procedure_change_keeps_raised_lines_in_its_requesters_result() {
    let (mut core, limits) = tree_core();
    core.tasks.set_kept_starts(Box::new([CLOSER_START]));
    raised_delegate(
        &mut core,
        &limits,
        PROCEDURE,
        tasks::Contract::Change { connector: 2, kind: 1, words: 16, choices: Box::new([]) },
    );
    let (_, _, step) = core.tasks.procedure_due(CHILD).expect("due procedure");
    let read = core.tasks.procedure_offered(CHILD);
    let result = tasks::TaskResult::Change {
        connector: 2,
        kind: 1,
        resource: 3,
        title: tasks::ChangeTitle::new(b"Changed".as_slice().into()),
        words: RESULT_WORDS.into(),
        raised: RAISED.into(),
    };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: ReplyTo::new(TO),
            task: CHILD,
            step,
            read,
            decision: tasks::ProcedureDecision::new(StepEnd::Result(result.clone())),
        },
    );
    assert_raised_delivery(&mut core, &limits, result);
}
