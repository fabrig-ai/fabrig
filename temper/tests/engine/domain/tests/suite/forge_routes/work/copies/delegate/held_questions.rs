//! The change walk on the two dials, and what releases a copy chat's held question.
use super::*;
use skein_lib::{Duration, Time};

const PROJECT_WAYS: &[u8] = br"
offer = ['change']
[defaults]
questions = 'up'

[[defaults.sets]]
name = 'budgets'
patterns = ['tools/tiers/budgets.toml']
reaches = 'must-ask'

[[defaults.sets]]
name = 'code-rules'
patterns = ['AGENTS.md', 'DESIGN.md', '*/AGENTS.md', 'skein/docs/foundation/**']
reaches = 'must-ask'

[[defaults.sets]]
name = 'schemas'
patterns = ['*/crates/*/schema/**']
reaches = 'ask'
";

fn dependency(answers: Option<u64>) -> engine::Tool {
    let engine::Tool::Decided(mut call) = decided::tool(Kind::Dependency) else { unreachable!("decided call") };
    call.question = b"Which dependency should we add?".as_slice().into();
    call.options = Box::new([b"crc32fast".as_slice().into(), b"None".as_slice().into()]);
    call.paths =
        Box::new([b"temper/crates/temper-store/Cargo.toml".as_slice().into(), b"Cargo.lock".as_slice().into()]);
    call.answers = answers;
    engine::Tool::Decided(call)
}

fn change_walk() -> (World, engine::Assignment, u64, engine::Assignment) {
    let method = [b"takes = ['words']\n".as_slice(), GIVE].concat();
    start_handover(PROJECT_WAYS, &method, Always::Neither, 8)
}

#[test]
fn on_as_set_a_dependency_asks_only_after_the_chat_keeps_its_suggestion() {
    let (mut world, first, change, builder) = change_walk();
    let answer = world.scripted_call(&builder, 1, dependency(None));
    assert_eq!(
        answer,
        engine::CallAnswer::Decided {
            took: None,
            reach: Some(decided::reach(Kind::Dependency, Class::Ask, false)),
            feedback: None,
        }
    );
    let [asked] = decided::rows(&world).try_into().expect("builder's asked row");
    assert_eq!((asked.task, asked.party, asked.took), (builder.task, 1, None));
    assert_eq!(asked.reach.reason, Reason::Kind);

    world.producer_question(&builder, 2, b"Which dependency should we add?");
    let chat = next_chat(&mut world, first.task, first.attempt);
    let question = open_question(&mut world, chat.task, change);
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    watch_copy(&mut world, chat.task);
    let before = watched_copy(&mut world);
    assert!(before.started.as_slice()[0].questions.is_empty());
    assert_ne!(before.started.as_slice()[0].state.as_ref(), b"asks you");
    world.drain_cut();

    let answer = ask_with_suggestion(&mut world, &chat, question);
    decided::assert_feedback(
        &answer,
        &format!(
            "Ask: dependency asks your person unless their dial is hands-off. Your suggestion crc32fast waits beside question {question} for your person."
        ),
        false,
    );
    assert_eq!(question_needs(&world, question), [chat.task]);
    let [_, row] = decided::rows(&world).try_into().expect("builder and chat asked rows");
    assert_eq!(row.task, chat.task);
    assert_eq!(row.took, None);
    assert_eq!(row.answered, Some(forge_top::DecisionAnswer { asker: change, question, head: None }));
    let engine::Tool::Decided(call) = dependency(Some(question)) else { unreachable!("decided call") };
    assert_eq!(row.suggestion, Some(forge_top::Suggestion { options: call.options, took: call.took, why: call.why }));
    let copy = watched_copy(&mut world);
    let [asked] = copy.started.as_slice()[0].questions.as_slice() else { panic!("one question: {copy:?}") };
    assert_eq!(asked.number, question);
    let suggestion = asked.suggestion.as_ref().expect("the first visible question already has the suggestion");
    assert_eq!(suggestion.took.as_ref(), b"crc32fast");
    world.close();
}

fn ask_with_suggestion(world: &mut World, chat: &engine::Assignment, question: u64) -> engine::CallAnswer {
    world.scripted_read_inbox(chat);
    let call = engine::Call {
        completion: live_task(world, chat.task).turn() + 1,
        position: 1,
        tool: dependency(Some(question)),
    };
    let before = world.answers.len();
    let event = world.protocol.call(CHANNEL, chat.task, chat.attempt, 201, call);
    world.send(event);
    let mut committed_together = false;
    for _ in 0..BOUND {
        for (_, writes) in &world.store.pending {
            if writes.iter().any(|write| {
                matches!(write,
                engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(),
                    forge_top::Stored::Decided(row) if row.suggestion.is_some()))
            }) {
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Core(
                    core::Record::Tasks(tasks::Stored::Live(row)))) if row.number == chat.task
                        && row.question_lines.iter().any(|line| line.message == question && line.held_until.is_none()))),
                    "the suggestion and release share a commit");
                committed_together = true;
            }
        }
        if committed_together
            && world.store.pending.is_empty()
            && let Some(answer) = world.answers.get(before)
        {
            return answer.clone();
        }
        world.tick();
    }
    panic!("chat's suggestion not kept and answered: {:?}", world.answers);
}

#[test]
fn on_hands_off_the_builder_decides_a_dependency_for_the_chats_person() {
    let (mut world, chat, change, builder) = change_walk();
    decided::set_dial(&mut world, forge_top::DialPosition::HandsOff);
    let answer = world.scripted_call(&builder, 1, dependency(None));
    assert_eq!(
        answer,
        engine::CallAnswer::Decided {
            took: Some(b"crc32fast".as_slice().into()),
            reach: Some(decided::reach(Kind::Dependency, Class::Ask, true)),
            feedback: None,
        }
    );
    let [row] = decided::rows(&world).try_into().expect("one decision listed");
    assert_eq!((row.task, row.party, row.took), (builder.task, 1, Some(0)));
    assert!(live_task(&world, change).question_lines.is_empty());
    assert!(live_task(&world, chat.task).question_lines.is_empty());
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    assert!(core.people.inbox_needs(1).expect("person's inbox").is_empty());
    world.close();
}

fn question_bound(world: &World, chat: u64, question: u64) -> Time {
    let row = live_task(world, chat);
    let asked = row.inbox.iter().find(|word| word.number == question).expect("chat hears its question");
    let expected = asked.at.as_nanos() + Duration::from_secs(600).as_nanos();
    let line = row.question_lines.iter().find(|line| line.message == question).expect("the question's line");
    assert_eq!(line.held_until, Some(skein_lib::Wall::from_nanos(expected)));
    Time::from_nanos(expected)
}

#[test]
fn deciding_while_held_answers_the_asker_without_a_need_even_after_the_bound() {
    let AskingHandover { mut world, chat, change, producer, question, .. } =
        asking_handover("decide", Class::Ask, Always::Neither, false, 8);
    let bound = question_bound(&world, chat.task, question);
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    decided::assert_feedback(
        &answer,
        &format!("Decided: your answer Small went to task {change}'s question {question}."),
        false,
    );
    let ticket = jig_domain_core::test_access::core(world.root.test_engine())
        .tasks
        .question_ticket(chat.task, question)
        .expect("settled question");
    assert_eq!(ticket.by, Some(tasks::QuestionAnswerer::Task(chat.task)));
    crate::forge_routes::questions::wait_answer(&mut world, producer.task, change);
    assert!(crate::forge_routes::questions::replies(&world, producer.task, change).iter().any(|word| {
        matches!(word.kind, tasks::MessageKind::Answer { .. }) && word.words.as_ref() == b"Small\n\nFits the design"
    }));
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    world.advance_to(bound.saturating_add(Duration::from_secs(1)));
    world.tick();
    world.drain_cut();
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    world.close();
}

#[test]
fn at_ten_minutes_a_held_question_reaches_the_person_and_notifies_the_copy_watch() {
    let AskingHandover { mut world, chat, question, .. } =
        asking_handover("ask", Class::Ask, Always::Neither, false, 8);
    let bound = question_bound(&world, chat.task, question);
    watch_copy(&mut world, chat.task);
    assert!(watched_copy(&mut world).started.as_slice()[0].questions.is_empty());
    world.drain_cut();

    let interval = world.tick_interval;
    world.tick_interval = Duration::ZERO;
    world.advance_to(Time::from_nanos(bound.as_nanos() - 1));
    world.tick();
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    assert!(world.oracle_documents.is_empty(), "the question has not changed the copy's read");
    world.advance_to(bound);
    for _ in 0..BOUND {
        world.tick();
        if !question_needs(&world, question).is_empty() {
            break;
        }
    }
    assert_eq!(world.env.now, bound);
    assert_eq!(question_needs(&world, question), [chat.task]);
    world.tick_interval = interval;
    let copy = watched_copy(&mut world);
    let [asked] = copy.started.as_slice()[0].questions.as_slice() else { panic!("one question: {copy:?}") };
    assert_eq!(asked.number, question);
    assert!(asked.suggestion.is_none());

    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    assert!(matches!(
        answer,
        engine::CallAnswer::Decided { feedback: Some(forge_top::DecidedFeedback::Suggested { .. }), .. }
    ));
    assert!(decided::rows(&world)[0].suggestion.is_some());
    assert_eq!(question_needs(&world, question), [chat.task]);
    world.close();
}

#[test]
fn closing_a_copy_moves_a_held_question_to_the_person_and_notifies_the_copy_watch() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("ask", Class::Ask, Always::Neither, false, 8);
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    watch_copy(&mut world, chat.task);
    assert!(watched_copy(&mut world).started.as_slice()[0].questions.is_empty());
    world.drain_cut();

    super::super::watch::start_close(&mut world, chat.task);
    assert!(live_task(&world, chat.task).grace.is_some(), "still in the close's grace");
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
    assert_eq!(question_needs(&world, question), [change]);
    assert_eq!(watched_copy(&mut world).state, temper_client_protocol_wire::v1::CopyState::Closed);
    world.close();
}
