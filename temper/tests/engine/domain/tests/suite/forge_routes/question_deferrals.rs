//! A host `message` defers the question its caller holds (jig/docs/design/domain/tasks/deferrals.md, 3).
use super::*;
use temper_engine_domain_world::fixtures::report_delegate;

const CHANNEL: Token = Token::new(7);
const REASON: &str = "Waiting for the measurements";
const TIMER_DELAY: Duration = Duration::from_secs(60);

#[test]
fn a_stock_coordinator_defers_only_a_question_it_holds() {
    let (mut world, coordinator, _) = goal_branch::running_stock_goal();
    assert_eq!(coordinator.charter, 5);
    let (asker, peer) = delegates(&mut world, &coordinator);
    let held = ask(&mut world, &asker, coordinator.task, 103);
    let elsewhere = ask(&mut world, &asker, peer.task, 104);

    let at = skein_lib::Wall::from_nanos(world.env.wall.as_nanos() + TIMER_DELAY.as_nanos());
    let (error, text) = defer(&mut world, &coordinator, asker.task, held, at, 1);
    assert!(!error, "{}", String::from_utf8_lossy(&text));
    assert_eq!(text.as_ref(), format!("Question {held} deferred").as_bytes());
    let kept = holding(&world, coordinator.task, held).deferral.clone().expect("deferral committed on its holding");
    assert_eq!(kept.until, tasks::DeferUntil::At { at });
    assert_eq!(kept.words.as_ref(), REASON.as_bytes());

    let (error, text) = defer(&mut world, &coordinator, asker.task, elsewhere, at, 2);
    assert!(error);
    assert_eq!(
        text.as_ref(),
        format!("Refused: question {elsewhere} is not held by this task; only its current holder defers it").as_bytes(),
    );
    assert!(question_line(&world, peer.task, elsewhere).holding.as_ref().is_none_or(|h| h.deferral.is_none()));
    assert_eq!(holding(&world, coordinator.task, held).deferral.as_ref(), Some(&kept));
    world.close();
}

fn delegates(world: &mut World, coordinator: &engine::Assignment) -> (engine::Assignment, engine::Assignment) {
    let batch = [b"Check the measurements".as_slice(), b"Prepare a report"].map(|words| {
        let mut delegate = report_delegate(words, Box::new([]));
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

fn holding(world: &World, holder: u64, question: u64) -> &tasks::QuestionHolding {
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
    at: skein_lib::Wall,
    position: u32,
) -> (bool, Box<[u8]>) {
    let at = at.as_nanos();
    let input = format!(
        r#"{{"target":{asker},"question":{question},"form":"defer","words":"{REASON}","until":{{"at":{at}}}}}"#
    );
    let completion = live_task(world, run.task).turn + 1;
    let name: Box<[u8]> = [run.attempt.to_be_bytes().as_slice(), &completion.to_be_bytes(), &position.to_be_bytes()]
        .concat()
        .into_boxed_slice();
    world.protocol.host_calls = true;
    world.send(protocol::up(
        CHANNEL,
        host::LinkUp::Call {
            contract: temper_engine_smith::wire::VERSION,
            run: Token::new(run.task),
            attempt: Token::new(run.attempt),
            call: name.clone(),
            tool: b"message".as_slice().into(),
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
