//! Connector task snapshots preserve what the decision finds in the tasks child.
use super::*;
use contract::requests::{self, ApplicationScope};

const ROOT: u64 = 1;
const CHILD: u64 = 2;
const GRANDCHILD: u64 = 3;
const PERSON: tasks::Party = tasks::Party::Person(2);
const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: 2, code: 1 };
const TO: Token = Token::new(40);

fn make_member(core: &mut Core, limits: &Limits, requester: tasks::Party, member: tasks::New) {
    let number = member.number;
    fixtures::make_batch(core, limits, requester, Box::new([member]));
    assert!(core.tasks.task(number).is_some(), "made task {number}");
}

fn recipe(name: &[u8], executor: tasks::RecipeExecutor, delegates: Box<[tasks::recipes::Edge]>) -> tasks::Recipe {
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
        name: b"sample".as_slice().into(),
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
    let work = Some(ops::WorkBinding { name: b"sample".as_slice().into(), revision: 8 });
    assert_eq!(
        context.lineage.as_ref(),
        &[
            ops::AncestorContext {
                task: CHILD,
                executor: PROCEDURE,
                contract: tasks::Contract::Report { words: 64 },
                requester: tasks::Party::Task(ROOT),
                work: work.clone()
            },
            ops::AncestorContext {
                task: ROOT,
                executor: tasks::Executor::Agent { charter: 1 },
                contract: tasks::Contract::Report { words: 64 },
                requester: PERSON,
                work
            },
        ]
    );
    assert!(core.tasks.run_context(ROOT).expect("root").lineage.is_empty());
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

fn message(core: &mut Core, limits: &Limits, task: u64, from: tasks::Party, kind: tasks::MessageKind, words: &[u8]) {
    send_task(
        core,
        limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(TO),
            project: 1,
            operation: tasks::Message {
                task,
                word: tasks::Word {
                    number: 1,
                    from,
                    kind,
                    words: words.into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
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

fn claim(core: &mut Core, limits: &Limits, attempt: u64) {
    let reasons = core.tasks.run_context(ROOT).expect("goal about to be claimed").reasons;
    send_task(core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(TO), task: ROOT });
    send_task(
        core,
        limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            reply_to: ReplyTo::new(TO),
            task: ROOT,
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
    assert_eq!(core.tasks.task(ROOT).expect("goal").phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
}

fn end(core: &mut Core, limits: &Limits, attempt: u64, end: tasks::End) {
    send_task(core, limits, tasks::Event::Started { task: ROOT, attempt });
    let context = core.tasks.run_context(ROOT).expect("running goal");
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
    send_task(
        core,
        limits,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(TO),
            task: ROOT,
            attempt,
            end,
            saved: None,
            cause: tasks::Cause::Priced { cumulative: 0 },
        },
    );
}

#[test]
fn the_closer_sees_the_goals_claim_then_its_parked_report() {
    let (mut core, limits) = tree_core();
    core.tasks.set_kept_starts(Box::new([tasks::KeptStart { connector: 2, code: 1 }]));
    let mut goal = new_row(&core, ROOT, PERIOD, Some(3));
    goal.flags.ended_by = tasks::EndedBy::Closer(tasks::Closer { connector: 2, code: 1 });
    goal.authority.delegation.kinds =
        Box::new([tasks::AuthorityExecutor::Charter(1), tasks::AuthorityExecutor::Procedure(1)]);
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
    let result = tasks::TaskResult::Report { words: b"Work complete.".as_slice().into() };
    end(&mut core, &limits, 2, tasks::End::Finished { result: result.clone(), cancel_delegates: false });

    let context = core.tasks.run_context(CHILD).expect("closer after the finish");
    let goal = context.goal.expect("tracked goal");
    assert_eq!(
        (goal.task, goal.phase, goal.parked_result),
        (ROOT, tasks::Phase::Active(tasks::Active::Idle), Some(result))
    );
}

#[test]
fn a_party_application_request_names_a_task_the_party_cannot_see() {
    let (mut core, limits) = tree_core();
    core.opened = true;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut hidden = new_row(&core, ROOT, PERIOD, None);
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(2));
    hidden.executor = executor;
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
