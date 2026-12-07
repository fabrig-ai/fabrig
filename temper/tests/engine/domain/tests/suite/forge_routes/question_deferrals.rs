//! A host `message` defers the question its caller holds (jig/docs/design/domain/tasks/deferrals.md, 3).
use super::{goal_questions, *};
use jig_domain_core::{
    Bound, Unbounded, Wait, WaitDeferral, WaitKind, WaitObject,
    documents::{Document, Task, TaskQuery},
    reads::{self, WaitQuery},
};
use temper_engine_domain_world::fixtures::report_delegate;

const CHANNEL: Token = Token::new(7);
const REASON: &str = "Waiting for the measurements";

#[test]
fn a_stock_coordinator_defers_only_a_question_it_holds() {
    let (mut world, coordinator, _) = goal_branch::running_stock_goal_after(|world| {
        goal_branch::method_room(world);
        let method = goal_branch::report_way();
        temper_engine_domain_world::starting::publish(
            world,
            &[
                (b".temper/ways.toml", b"offer = ['goal']\n"),
                (b".temper/ways/goal.toml", method.as_bytes()),
                goal_branch::COORDINATOR,
                goal_branch::BUILDER,
            ],
            false,
        );
    });
    assert_eq!(coordinator.charter, 5);
    let (asker, peer) = delegates(&mut world, &coordinator);
    let held = ask(&mut world, &asker, coordinator.task, 103);
    let elsewhere = ask(&mut world, &asker, peer.task, 104);

    let watched = peer.task;
    let (error, text) = defer(&mut world, &coordinator, asker.task, held, watched, 1);
    assert!(!error, "{}", String::from_utf8_lossy(&text));
    assert_eq!(text.as_ref(), format!("Question {held} deferred").as_bytes());
    let kept = holding(&world, coordinator.task, held).deferral.clone().expect("deferral committed on its holding");
    assert_eq!(kept.until, tasks::DeferUntil::Task { task: watched });
    assert_eq!(kept.words.as_ref(), REASON.as_bytes());

    let (error, text) = defer(&mut world, &coordinator, asker.task, elsewhere, watched, 2);
    assert!(error);
    assert_eq!(
        text.as_ref(),
        format!("Refused: question {elsewhere} is not held by this task; only its current holder defers it").as_bytes(),
    );
    assert!(question_line(&world, peer.task, elsewhere).holding.as_ref().is_none_or(|h| h.deferral.is_none()));
    assert_eq!(holding(&world, coordinator.task, held).deferral.as_ref(), Some(&kept));
    world.close();
}

#[test]
fn a_deferred_relay_question_is_the_changes_first_wait() {
    const DEFER_RELAY: u64 = 105;
    const ANSWER_RELAY: u64 = 106;
    const REPLY: &[u8] = b"Use the measurements as given.";
    let goal_questions::Story { mut world, goal, a: change, b: upstream, main, producer, .. } =
        goal_questions::independent();
    let project = live_task(&world, goal.task).project;
    let (asked, relayed) = goal_questions::ask_up(&mut world, &producer, change);
    let object = WaitObject::Question { number: relayed, answerer: goal.task };
    let before = change_document(&mut world, change).wait.expect("the relay's existing first wait");
    // This goal has a person requester, not a task it can target with `message`.
    let until = tasks::DeferUntil::Task { task: upstream };
    let before_act = world.env.wall;
    let answer = world.scripted_call(
        &goal,
        DEFER_RELAY,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Defer { question: relayed, until },
            words: REASON.as_bytes().into(),
        },
    );
    let Some(kept) = &holding(&world, goal.task, relayed).deferral else {
        panic!("the goal's committed act: {answer:?}")
    };
    let act = kept.since;
    assert!((before_act..=world.env.wall).contains(&act));
    let expected = Wait {
        task: change,
        kind: WaitKind::Question,
        object: object.clone(),
        deferral: Some(WaitDeferral { until, words: REASON.as_bytes().into(), since: act }),
        ..before
    };
    let task = change_document(&mut world, change);
    assert_eq!(task.waits.as_slice().first(), Some(&expected));
    assert_eq!(task.wait.as_ref(), Some(&expected));
    assert!(
        task.waits.iter().any(|wait| wait.kind == WaitKind::Delegate && wait.object == WaitObject::Task(producer.task))
    );
    assert!(!task.waits.iter().any(|wait| wait.kind == WaitKind::Step));
    assert_eq!(line_wait(&mut world, project, goal.task, change), Some(expected.clone()));
    assert_eq!(project_waits(&mut world, project, change, &object), [expected]);

    let measuring = goal_questions::next_producer(&mut world, upstream);
    goal_questions::land(&mut world, goal.task, upstream, &measuring, main, b"B", b"Done: measured B.");
    world.goal_answer(&goal, ANSWER_RELAY, change, relayed, REPLY);
    goal_questions::resumed(&mut world, &producer, change, asked, REPLY);
    assert!(!change_document(&mut world, change).waits.iter().any(|wait| wait.object == object));
    assert_eq!(project_waits(&mut world, project, change, &object).as_slice(), &[]);
    world.close();
}

#[test]
fn a_goal_defers_a_relayed_question_until_its_requester_answers() {
    const ASK_REQUESTER: u64 = 111;
    const DEFER_RELAY: u64 = 112;
    const ANSWER_RELAY: u64 = 113;
    const REPLY: &[u8] = b"Use the measurements as given.";
    const QUIET_TICKS: u32 = 10;
    let (mut world, milestone, goal, change) = work::milestone_goal_with_relay();
    assert_eq!(goal.charter, 5);
    assert_eq!(live_task(&world, goal.task).requester, tasks::Party::Task(milestone));
    let project = live_task(&world, goal.task).project;
    let producer = goal_questions::next_producer(&mut world, change);
    let (asked, relay) = ask_relay(&mut world, &producer, change, goal.task);
    world.scripted_read_inbox(&goal);
    assert!(holding(&world, goal.task, relay).heard.is_some());
    let answer = world.scripted_call(
        &goal,
        ASK_REQUESTER,
        engine::Tool::Message {
            target: milestone,
            form: engine::MessageForm::Question,
            words: b"Should we use the measurements as given?".as_slice().into(),
        },
    );
    let engine::CallAnswer::Sent { message: question, deferred: false, .. } = answer else {
        panic!("the goal asks its requester: {answer:?}");
    };
    let requester_question = WaitObject::Entry {
        kind: people::EntryKind::Question { message: question },
        at: tasks::EscalationHolder::Person(match live_task(&world, milestone).requester {
            tasks::Party::Person(person) => person,
            other => panic!("the gathering's requester is a person: {other:?}"),
        }),
    };
    assert!(change_document(&mut world, goal.task).waits.iter().any(|wait| {
        wait.kind == WaitKind::Party
            && wait.object == requester_question
            && matches!(wait.bound, jig_domain_core::Bound::At { .. })
    }));
    let before = change_document(&mut world, change).wait.expect("the relay's first wait before deferral");
    assert_eq!(before.kind, WaitKind::Question);
    assert_eq!(before.object, WaitObject::Question { number: relay, answerer: goal.task });
    assert!(before.deferral.is_none());
    let until = tasks::DeferUntil::Answer { question };
    let before_act = world.env.wall;
    let answer = world.scripted_call(
        &goal,
        DEFER_RELAY,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Defer { question: relay, until },
            words: REASON.as_bytes().into(),
        },
    );
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
    assert_eq!(rendered.text(), format!("Question {relay} deferred").as_bytes());
    let since = holding(&world, goal.task, relay).deferral.as_ref().expect("committed deferral").since;
    assert!((before_act..=world.env.wall).contains(&since));
    let expected = Wait {
        bound: Bound::None(Unbounded::Behind(goal.task)),
        deferral: Some(WaitDeferral { until, words: REASON.as_bytes().into(), since }),
        ..before
    };

    park(&mut world, &goal);
    world.until(Until::Ready);
    for _ in 0..QUIET_TICKS {
        world.tick();
        assert_eq!(live_task(&world, goal.task).phase, tasks::Phase::Active(tasks::Active::Idle));
        assert!(world.assigned.iter().all(|run| run.task != goal.task || run.attempt <= goal.attempt));
        let holding = holding(&world, goal.task, relay);
        assert_eq!(holding.reminder, None, "no reminder for the deferred relay");
        assert!(!holding.reminded);
    }

    let task = change_document(&mut world, change);
    assert_eq!(task.wait.as_ref(), Some(&expected));
    assert_eq!(task.waits.as_slice().first(), Some(&expected));
    assert_eq!(line_wait(&mut world, project, goal.task, change), Some(expected.clone()));
    assert_eq!(
        project_waits(&mut world, project, change, &expected.object).as_slice(),
        std::slice::from_ref(&expected)
    );
    assert_printed_deferral(&mut world, project, change, producer.task, asked, question, since);

    b2_tree::person_answers_with(&mut world, milestone, question, REPLY);
    let resumed = met_run(&mut world, &goal, change, relay, question);
    world.goal_answer(&resumed, ANSWER_RELAY, change, relay, REPLY);
    goal_questions::resumed(&mut world, &producer, change, asked, REPLY);
    assert!(!change_document(&mut world, change).waits.iter().any(|wait| wait.object == expected.object));
    assert_eq!(project_waits(&mut world, project, change, &expected.object).as_slice(), &[]);
    world.oracle_settle();
}

fn park(world: &mut World, run: &engine::Assignment) {
    park_after_turn(world, run, None, live_task(world, run.task).turn());
}

fn ask_relay(world: &mut World, producer: &engine::Assignment, change: u64, goal: u64) -> (u64, u64) {
    const WORDS: &[u8] = b"Which measurements should I use?";
    let asked = world.producer_question(producer, 110, WORDS);
    park(world, producer);
    world.until(Until::Ready);
    let relay = questions::replies(world, goal, change)
        .into_iter()
        .find(|word| word.kind == tasks::MessageKind::Question && word.words.as_ref() == WORDS)
        .expect("the goal receives the change's relay")
        .number;
    assert_ne!(asked, relay);
    (asked, relay)
}

fn assert_printed_deferral(
    world: &mut World,
    project: u32,
    change: u64,
    producer: u64,
    asked: u64,
    question: u64,
    since: skein_lib::Wall,
) {
    use temper_engine_domain_world::tier_task_show::{show_change, show_project_waits};
    let at = since.utc_second();
    let minute = std::str::from_utf8(&at[..16]).expect("UTC minute").replace('T', " ");
    let text = format!("deferred since {minute} UTC: waiting for the answer to question {question}, because {REASON}");
    for (printed, prefix) in [
        (show_change(world, change), format!("  producer question {asked} of task {producer} · asked of requester, ")),
        (show_project_waits(world, project), format!("{change} ")),
    ] {
        assert_eq!(printed.status, 0, "{printed:?}");
        let stdout = std::str::from_utf8(&printed.stdout).expect("ctl text");
        assert!(stdout.lines().any(|line| line.starts_with(&prefix) && line.contains(&text)), "{stdout}");
    }
}

fn met_run(world: &mut World, goal: &engine::Assignment, change: u64, relay: u64, question: u64) -> engine::Assignment {
    world.until(Until::Ready);
    let run = world
        .assigned
        .iter()
        .rev()
        .find(|run| run.task == goal.task && run.attempt > goal.attempt)
        .expect("a new goal run after the requester answers");
    assert!(!run.messages.iter().any(|word| word.kind == tasks::MessageKind::QuestionReminder { question: relay }));
    let met = format!(
        "Your deferral of question {relay} is met: the answer to question {question} has come. You deferred it because {REASON}. Answer it, or defer it again."
    );
    assert!(
        run.messages.iter().any(|word| word.from == tasks::Party::Task(change)
            && word.kind == tasks::MessageKind::DeferralMet { question: relay }
            && word.words.as_ref() == met.as_bytes()),
        "{:?}",
        run.messages
    );
    assert!(live_task(world, goal.task).run().expect("hosted fixture").reasons.contains(tasks::Reasons::QUESTION));
    let waiting = run
        .sections
        .iter()
        .find_map(|section| match &section.body {
            engine::BriefBody::Text(text)
                if section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Waiting) =>
            {
                Some(text.as_ref())
            }
            _ => None,
        })
        .expect("the met deferral is still in the brief");
    let entry = format!(
        "Task {change} asks (question {relay}); answer with message target={change}, form=answer, question={relay}:\nDeferred until the answer to question {question}, because {REASON}. It is met.\n"
    );
    assert!(skein_lib::bytes::find(waiting, entry.as_bytes()).is_some(), "{}", String::from_utf8_lossy(waiting));
    run.clone()
}

fn change_document(world: &mut World, change: u64) -> Box<Task> {
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task: change }) else {
        panic!("change document")
    };
    let Document::Task(task) = *document else { panic!("task document") };
    task
}

fn line_wait(world: &mut World, project: u32, goal: u64, change: u64) -> Option<Wait> {
    let query = TaskQuery {
        project: Some(project),
        requester: Some(tasks::Party::Task(goal)),
        ..jig_test_profile::fixtures::own_tasks()
    };
    let reads::Answer::Tasks(page) = world.party_read(reads::Read::Tasks { query, live: None, ended: None }) else {
        panic!("goal's task lines")
    };
    page.live.iter().find(|line| line.chip.number == change).expect("change line").wait.clone()
}

fn project_waits(world: &mut World, project: u32, task: u64, object: &WaitObject) -> Vec<Wait> {
    let query = WaitQuery { project, kind: None, party: None, due: None };
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let reads::Answer::Waits(page) = world.party_read(reads::Read::Waits { query, after: after.clone() }) else {
            panic!("project waits")
        };
        found.extend(
            page.rows
                .iter()
                .filter(|row| row.wait.task == task && &row.wait.object == object)
                .map(|row| row.wait.clone()),
        );
        let Some(next) = page.after else { return found };
        assert_ne!(after.as_ref(), Some(&next), "project waits cursor advances");
        after = Some(next);
    }
}

fn delegates(world: &mut World, coordinator: &engine::Assignment) -> (engine::Assignment, engine::Assignment) {
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let work = core.work(coordinator.task).expect("goal recipes");
    let recipe = work.named(b"report").expect("report recipe");
    let batch = [b"Check the measurements".as_slice(), b"Prepare a report"].map(|words| {
        let mut delegate = report_delegate(words, Box::new([]));
        delegate.executor = tasks::Executor::Agent { charter: coordinator.charter };
        delegate.recipe = Some(recipe.name.clone());
        delegate.charter = recipe.charter_ref(&work.name);
        delegate.contract = recipe.template.contract.clone();
        delegate.flags = recipe.template.flags;
        delegate.label = recipe.template.label;
        delegate.wake = recipe.template.wake;
        delegate.authority = live_task(world, coordinator.task).authority.clone();
        delegate.authority.budget.spend = 10_000;
        delegate.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        delegate
    });
    let answer = world.scripted_call(coordinator, 101, engine::Tool::Delegate { batch: Box::new(batch) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("delegates admitted: {answer:?}") };
    let [asker, peer] = made.as_ref() else { panic!("two delegates") };
    let (left, right) = (asker.task, peer.task);
    assert_eq!(
        world.scripted_call(coordinator, 102, engine::Tool::Introduce { left, right }),
        engine::CallAnswer::Introduced
    );
    world.until(Until::Ready);
    let run = |task| world.assigned.iter().find(|run| run.task == task).expect("delegate assigned").clone();
    (run(left), run(right))
}

fn ask(world: &mut World, asker: &engine::Assignment, target: u64, name: u64) -> u64 {
    let answer = world.scripted_call(
        asker,
        name,
        engine::Tool::Message { target, form: engine::MessageForm::Question, words: b"Ready?".as_slice().into() },
    );
    let engine::CallAnswer::Sent { message, deferred: false, .. } = answer else { panic!("question sent: {answer:?}") };
    message
}

fn holding(world: &World, holder: u64, question: u64) -> &tasks::HoldingState {
    question_line(world, holder, question).holding.as_ref().expect("the holder kept its progress")
}

fn question_line(world: &World, holder: u64, question: u64) -> &tasks::QuestionLine {
    live_task(world, holder).question_lines.iter().find(|line| line.message == question).expect("question position")
}

fn defer(
    world: &mut World,
    run: &engine::Assignment,
    asker: u64,
    question: u64,
    watch: u64,
    position: u32,
) -> (bool, Box<[u8]>) {
    let input = format!(
        r#"{{"target":{asker},"question":{question},"form":"defer","words":"{REASON}","until":{{"task":{watch}}}}}"#
    );
    host_write(world, run, b"message", input, position)
}

pub(super) fn host_write(
    world: &mut World,
    run: &engine::Assignment,
    tool: &[u8],
    input: String,
    position: u32,
) -> (bool, Box<[u8]>) {
    host_write_for_contract(world, run, tool, input, position, temper_engine_smith::wire::VERSION)
}

pub(super) fn host_write_for_contract(
    world: &mut World,
    run: &engine::Assignment,
    tool: &[u8],
    input: String,
    position: u32,
    contract: u16,
) -> (bool, Box<[u8]>) {
    let completion = live_task(world, run.task).turn() + 1;
    let name: Box<[u8]> = [run.attempt.to_be_bytes().as_slice(), &completion.to_be_bytes(), &position.to_be_bytes()]
        .concat()
        .into_boxed_slice();
    world.protocol.host_calls = true;
    world.send(protocol::up(
        CHANNEL,
        host::LinkUp::Call {
            contract,
            run: Token::new(run.task),
            attempt: Token::new(run.attempt),
            call: name.clone(),
            tool: tool.into(),
            input: input.into_bytes().into_boxed_slice(),
            writes: true,
            deadline: Duration::from_secs(10),
        },
        engine::Parts::none(),
    ));
    world.until(Until::Ready);
    world.protocol.host_calls = false;
    let (returned, error, text) = world.protocol.host_replies.pop().expect("defer answered");
    assert_eq!(returned, name);
    (error, text)
}
