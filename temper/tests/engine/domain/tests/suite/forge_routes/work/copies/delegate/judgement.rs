//! The change walk on the two dials and its copy chat's question judgements.
use super::*;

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
fn on_as_set_the_chat_keeps_a_suggestion_for_the_waiting_dependency_question() {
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
    assert_eq!(question_needs(&world, question), [chat.task]);
    let before = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [asked] = before.started[0].questions.as_ref() else { panic!("one waiting question") };
    assert_eq!(asked.number, question);
    assert!(asked.suggestion.is_none());
    assert_eq!(before.started[0].state.as_ref(), b"asks you");

    let answer = world.scripted_call(&chat, 201, dependency(Some(question)));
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
    let copy = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [asked] = copy.started[0].questions.as_ref() else { panic!("one question: {copy:?}") };
    assert_eq!(asked.number, question);
    let suggestion = asked.suggestion.as_ref().expect("the waiting question now has the suggestion");
    assert_eq!(suggestion.took.as_ref(), b"crc32fast");
    world.close();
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

#[test]
fn deciding_answers_the_asker_and_clears_the_persons_need() {
    let AskingHandover { mut world, chat, change, producer, question, .. } =
        asking_handover("decide", Class::Ask, Always::Neither, false, 8);
    assert_eq!(question_needs(&world, question), [chat.task]);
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
    world.close();
}

#[test]
fn closing_a_copy_moves_a_waiting_question_and_notifies_the_copy_watch() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("ask", Class::Ask, Always::Neither, false, 8);
    assert_eq!(question_needs(&world, question), [chat.task]);
    watch_copy(&mut world, chat.task);
    let before = watched_copy(&mut world);
    let [asked] = before.started.as_slice()[0].questions.as_slice() else { panic!("one waiting question") };
    assert_eq!(asked.number, question);
    world.drain_cut();

    super::super::watch::start_close(&mut world, chat.task);
    assert!(live_task(&world, chat.task).grace.is_some(), "still in the close's grace");
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
    assert_eq!(question_needs(&world, question), [change]);
    assert_eq!(watched_copy(&mut world).state, temper_client_protocol_wire::v1::CopyState::Closed);
    world.close();
}
