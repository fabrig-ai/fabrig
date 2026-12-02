//! Copy watch deliveries of joined facts (domain/copies/following.md, 7).
use super::{
    attention::{numbers, watch_offers, watched_offers},
    delegate, milestone,
    multiple::deliver_exit,
    *,
};
use delegate::hearing::{accept_work, accepted_goal, deliver_change, handover, landed, producer, red, review_is_live};
use temper_client_protocol_wire::v1 as c;
use temper_protocol_reaches::Class;

fn next_work(world: &mut World, condition: impl Fn(&c::CopyStarted) -> bool) -> c::CopyStarted {
    for _ in 0..BOUND {
        let copy = watched_copy(world);
        if let [work] = copy.started.as_slice()
            && condition(work)
        {
            return work.clone();
        }
    }
    panic!("the changed work was not delivered");
}

#[test]
fn a_copy_watch_follows_the_handovers_question_and_answer() {
    // Hand the work to an agent, with no change open into the base yet.
    let way = [b"takes = ['words']\n".as_slice(), GOAL].concat();
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['hand-it-over']\n[defaults]\nquestions = 'up'"),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/hand-it-over.toml", &way),
        ],
    );
    let (chat, run) = delegate::chat(&mut world);
    deliver_exit(&mut world, &run, b"hand-it-over", b"Proposed work");
    let task = accept_work(&mut world, chat);
    let agent = first_turn(&mut world, task);
    say(&mut world, chat, 182);
    world.drain_cut();
    watch_copy(&mut world, chat);
    assert_eq!(watched_copy(&mut world).started.as_slice()[0].state.as_ref(), b"working");

    let answer = world.scripted_call(
        &agent,
        1,
        engine::Tool::Message {
            target: chat,
            form: engine::MessageForm::Question,
            words: b"Which behaviour should we keep?".as_slice().into(),
        },
    );
    let engine::CallAnswer::Sent { message, .. } = answer else { panic!("question not sent: {answer:?}") };
    let asked = next_work(&mut world, |work| work.state.as_ref() == b"asks you");
    let [question] = asked.questions.as_slice() else { panic!("one question: {asked:?}") };
    assert_eq!((question.task, question.number), (task, message));
    delegate::person_answers(&mut world, chat, message);
    assert!(next_work(&mut world, |work| work.state.as_ref() == b"working").questions.is_empty());
    world.close();
}

#[test]
fn a_copy_watch_follows_review_and_landing_of_its_handover() {
    let mut world = world();
    let (chat, change) = handover(&mut world, b"Hand over the change");
    world.drain_cut();
    watch_copy(&mut world, chat);
    let view = watched_copy(&mut world);
    let [work] = view.started.as_slice() else { panic!("one handover: {view:?}") };
    assert_eq!(work.state.as_ref(), b"landing");
    assert_eq!(work.title, task_header(&mut world, change).0);

    deliver_change(&mut world, change, b"Small fix");
    assert_eq!(next_work(&mut world, |work| work.state.as_ref() == b"in review").task, change);
    landed(&mut world, change);
    assert_eq!(next_work(&mut world, |work| work.state.as_ref() == b"landed").task, change);
    world.close();
}

#[test]
fn a_copy_watch_follows_a_red_recorded_and_ended_by_its_goal() {
    const KEY: &[u8] = b"missing-tests";
    let (mut world, chat, goal) = accepted_goal();
    world.drain_cut();
    watch_copy(&mut world, chat);
    assert!(watched_copy(&mut world).started.as_slice()[0].reds.is_empty());

    red(
        &mut world,
        &goal,
        1,
        engine::RedCall::Record { key: KEY.into(), at: Box::new([0xab; 20]), why: b"The tests fail".as_slice().into() },
    );
    let work = next_work(&mut world, |work| !work.reds.is_empty());
    let [red_row] = work.reds.as_slice() else { panic!("one red: {work:?}") };
    assert_eq!((red_row.goal, red_row.key.as_ref()), (goal.task, KEY));
    red(&mut world, &goal, 2, engine::RedCall::End { key: KEY.into(), why: b"The tests pass".as_slice().into() });
    assert_eq!(next_work(&mut world, |work| work.reds.is_empty()).task, goal.task);
    world.close();
}

#[test]
fn a_copy_watch_follows_a_milestones_goals_made_and_landed() {
    let milestone::Offered { mut world, call, .. } = milestone::offered(false);
    watch_copy(&mut world, call.task);
    assert!(watched_copy(&mut world).started.is_empty());
    let answer = application(&mut world, milestone::ACCEPT, 187, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("milestone not started: {answer:?}");
    };
    let [first, _, _] = goals.as_ref() else { panic!("three goals: {goals:?}") };
    let made = next_work(&mut world, |work| {
        matches!(&work.milestone, Some(m) if m.goals == 3 && m.landed == 0) && work.state.as_ref() != b"starting"
    });
    assert_eq!(made.task, task);

    milestone::land_goal(&mut world, *first);
    let completed = next_work(&mut world, |work| matches!(&work.milestone, Some(m) if m.landed == 1));
    assert_eq!(completed.milestone.expect("milestone progress").goals, 3);
    world.close();
}

#[test]
fn a_copy_watch_follows_its_chats_answer_and_suggestion() {
    use crate::forge_routes::decided;
    for (class, answered) in [("decide", true), ("ask-away", false)] {
        let delegate::AskingHandover { mut world, chat, question, .. } =
            delegate::asking_handover(class, Class::Decide, delegate::Always::Neither, false, 8);
        watch_copy(&mut world, chat.task);
        let copy = watched_copy(&mut world);
        let [work] = copy.started.as_slice() else { panic!("one work row: {copy:?}") };
        assert_eq!(work.answered, 0);
        let [ask] = work.questions.as_slice() else { panic!("one open question: {work:?}") };
        assert_eq!(ask.number, question);
        assert!(ask.suggestion.is_none());

        let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
        assert!(matches!(answer, engine::CallAnswer::Decided { .. }), "{answer:?}");
        if answered {
            assert!(next_work(&mut world, |work| work.answered == 1).questions.is_empty());
        } else {
            let work = next_work(
                &mut world,
                |work| matches!(work.questions.as_slice(), [question] if question.suggestion.is_some()),
            );
            let [ask] = work.questions.as_slice() else { panic!("one suggested answer: {work:?}") };
            assert_eq!(ask.number, question);
            let suggestion = ask.suggestion.as_ref().expect("suggestion present");
            assert_eq!(suggestion.took.as_ref(), b"Small");
            assert_eq!(suggestion.why.as_ref(), b"Fits the design");
        }
        world.close();
    }
}

#[test]
fn a_copy_watch_follows_the_chat_parking_its_turn() {
    let (mut world, chat) = start_watched_chat();
    let run = first_turn(&mut world, chat);
    watch_copy(&mut world, chat);
    assert_eq!(watched_copy(&mut world).state, c::CopyState::Pairing);
    reply(&mut world, &run, engine::Parts::none());
    assert_eq!(watched_copy(&mut world).state, c::CopyState::Paused);
    world.close();
}

#[test]
fn the_copy_and_offers_watches_close_at_the_start_of_the_stock_grace() {
    let mut world = world();
    let (chat, change) = handover(&mut world, b"Hand over the change");
    producer(&mut world, change);
    let run = say(&mut world, chat, 182);
    deliver_exit(&mut world, &run, b"land", b"Another patch");
    say(&mut world, chat, 183);
    world.drain_cut();
    watch_offers(&mut world);
    assert_eq!(numbers(&watched_offers(&mut world)), [(chat, 2)]);
    watch_copy(&mut world, chat);
    assert_eq!(watched_copy(&mut world).state, c::CopyState::Pairing);

    let before = world.root.deployment().tasks;
    start_close(&mut world, chat);
    let holder = live_task(&world, chat);
    let grace = holder.grace.as_ref().expect("close is in its grace");
    let closing = holder.inbox.iter().find(|word| word.number == grace.message).expect("the finish word").at;
    assert_eq!(grace.until.as_nanos() - closing.as_nanos(), 5_000_000_000);
    assert!(world.env.wall < grace.until);
    assert!(matches!(holder.phase, tasks::Phase::Active(_)));
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
    assert_eq!(watched_copy(&mut world).state, c::CopyState::Closed);
    assert!(watched_offers(&mut world).rows.is_empty());

    assert_eq!(copy(&world, chat).offer(2).unwrap().state, forge_top::CopyOfferState::Standing);
    assert_eq!(
        application(&mut world, 184, 184, Application::AcceptOffer(accept_request(chat, 2))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 2,
            reason: forge_top::LandRefusal::Ended,
        })
    );
    assert_eq!(world.root.deployment().tasks, before, "a refusal makes nothing");
    assert!(live_task(&world, chat).grace.is_some(), "still within the grace");

    // The old work changes while a closed copy is still readable. Neither
    // it nor the refused accept is a change to this chat's watch subjects.
    deliver_change(&mut world, change, b"Small fix");
    for _ in 0..BOUND {
        if review_is_live(&world, change) {
            break;
        }
        world.tick();
    }
    assert!(review_is_live(&world, change), "the moved work entered review");
    world.drain_cut();
    assert!(live_task(&world, chat).grace.is_some(), "the closed copy is still readable");
    assert!(world.oracle_documents.is_empty(), "the closed chat and its offers were not marked");
    world.close();
}

pub(super) fn start_close(world: &mut World, chat: u64) {
    let task = chat.to_string();
    let args = [b"task".as_slice(), b"cancel", task.as_bytes(), b"End the chat", b"--key", b"close-with-grace"];
    let printed = temper_engine_domain_world::tier_task_show::call(world, &args, false, delegate::ctl_act);
    assert_eq!(printed.status, 0, "{printed:?}");
}

#[test]
fn a_copy_chat_cannot_answer_for_its_person_during_its_close_grace() {
    use crate::forge_routes::decided;
    for move_work in [true, false] {
        let delegate::AskingHandover { mut world, chat, change, question, .. } =
            delegate::asking_handover("decide", Class::Decide, delegate::Always::Neither, false, 8);
        assert_eq!(
            jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(chat.task, question),
            Some(1)
        );
        let link = if move_work {
            start_close(&mut world, chat.task);
            assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
            change
        } else {
            // A cancellation which did not include this delegate must not
            // let the last turn answer the question still addressed to it.
            review_person(
                &mut world,
                183,
                people::PartyIntent::one(
                    ApplicationScope::Project(PROJECT),
                    Op::Cancel {
                        task: chat.task,
                        reason: b"End the chat".as_slice().into(),
                        grace: Some(skein_lib::Duration::from_secs(5)),
                    },
                ),
            );
            world.drain_cut();
            assert_eq!(live_task(&world, change).requester, tasks::Party::Task(chat.task));
            chat.task
        };
        assert!(live_task(&world, chat.task).grace.is_some());
        assert_eq!(
            jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(link, question),
            Some(1)
        );

        let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
        decided::assert_feedback(&answer, &format!("answers: question {question} is not open in your inbox"), true);
        assert_eq!(decided::rows(&world), []);
        assert_eq!(
            jig_domain_core::test_access::core(world.root.test_engine())
                .tasks
                .question_ticket(link, question)
                .expect("open question")
                .by,
            None
        );
        assert_eq!(
            jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(link, question),
            Some(1)
        );
        assert!(live_task(&world, chat.task).grace.is_some(), "still within the grace");
        delegate::person_answers(&mut world, link, question);
        assert_eq!(
            jig_domain_core::test_access::core(world.root.test_engine())
                .tasks
                .question_ticket(link, question)
                .expect("settled question")
                .by,
            Some(tasks::QuestionAnswerer::Person(1)),
        );
        world.close();
    }
}
