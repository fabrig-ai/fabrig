//! The goal answers its closer's live change.
use super::*;
use temper_engine_domain_forge_closer::relay::{Held, Stands};
use temper_engine_domain_world::observed_run::ObservedRun;
const QUESTION: &[u8] = b"Two reds remain: known reds, or change the golden test's policy?";
const ANSWER: &[u8] = b"Use known reds.";

fn repairing_landing() -> (World, ObservedRun, Box<[u8]>, u64, u64, ObservedRun) {
    let (mut world, goal, branch, closer, landing) = landing_with_settlement(false);
    let repair = start_repair(&mut world, &branch, landing);
    let words = core::str::from_utf8(&live_task(&world, repair.task).spec.words).expect("repair context");
    assert!(
        words.contains(&format!("This change's current spec and rulings: task {landing} at spec revision 0.")),
        "{words}"
    );
    let spec = core::str::from_utf8(&live_task(&world, landing).spec.words).expect("landing spec");
    assert!(words.ends_with(&format!("Its current spec, at revision 0:\n{spec}")), "{words}");
    (world, goal, branch, closer, landing, repair)
}

fn landing_with_settlement(settle: bool) -> (World, ObservedRun, Box<[u8]>, u64, u64) {
    let (mut world, goal, branch) = goal_world_with_updates(
        CloseKind::fixture(settle),
        true,
        None,
        true,
        true,
        STEPS,
        None,
        false,
        Some(Duration::from_secs(3600)),
        3,
    );
    add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    if !settle {
        pending_head(&mut world, &branch);
    }
    let closer = make_closer(&mut world, &goal, 94);
    if settle {
        let job = close_job(&mut world);
        let tasks::Party::Task(change) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
        finish_close(&mut world, change, &branch, &job);
        wait_ended(&mut world, change);
        pending_head(&mut world, &branch);
    }
    let landing = wait_landing(&mut world, closer);
    (world, goal, branch, closer, landing)
}

fn pending_head(world: &mut World, branch: &[u8]) {
    let head = branch_tip(world, branch);
    status(world, head, raw::Check::Pending);
}

fn start_repair(world: &mut World, branch: &[u8], landing: u64) -> ObservedRun {
    let head = branch_tip(world, branch);
    status(world, head, raw::Check::Failed);
    let repair = producer_for(world, landing);
    assert_eq!(live_task(world, repair.task).requester, tasks::Party::Task(landing));
    assert_eq!(row(world, landing).delegate, Some((repair.task, change::Delegate::Repair(change::Repair::Ci))));
    repair
}
fn passed_up(world: &mut World, goal: u64, closer: u64, landing: u64) -> u64 {
    for _ in 0..STEPS {
        if let Some(word) = live_task(world, goal)
            .inbox
            .iter()
            .find(|word| word.from == tasks::Party::Task(closer) && word.kind == tasks::MessageKind::Question)
        {
            let expected =
                format!("Change {landing}, the goal's landing, asks:\n\n{}", String::from_utf8_lossy(QUESTION));
            assert_eq!(word.words.as_ref(), expected.as_bytes());
            return word.number;
        }
        world.tick();
    }
    panic!("closer passes the question up: {:?}; errors {:?}", closer_row(world, closer), world.call_errors);
}
fn ask(world: &mut World, goal: u64, closer: u64, landing: u64, agent: &engine::Assignment) -> (u64, u64) {
    let number = world.producer_question(agent, 110, QUESTION);
    let turns = live_task(world, agent.task).turn();
    park_after_turn(world, agent, None, turns);
    let up = passed_up(world, goal, closer, landing);
    assert_eq!(
        closer_row(world, closer).expect("closer record").relay.open.as_ref().expect("open closer question").stands,
        Stands::Asked { question: up, answer: None, held: None }
    );
    (number, up)
}
fn resumed(world: &mut World, agent: &engine::Assignment, number: u64) -> ObservedRun {
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().find(|run| run.task == agent.task && run.attempt > agent.attempt) {
            assert!(
                run.messages.iter().any(|word| word.kind == tasks::MessageKind::Answer { question: number }
                    && word.words.as_ref() == ANSWER)
            );
            return run.clone();
        }
        world.tick();
    }
    panic!("answer resumes the same agent: errors {:?}", world.call_errors);
}
fn repair_asks(restart: bool) {
    let (mut world, goal, branch, closer, landing, repair) = repairing_landing();
    let (number, up) = ask(&mut world, goal.task, closer, landing, &repair);
    let goal = controlling_goal(&mut world, &goal);
    if restart {
        world.drain_cut();
        let kept = closer_row(&world, closer).expect("closer record").relay.clone();
        world.restart_same();
        world.until(Until::Ready);
        assert_eq!(closer_row(&world, closer).expect("closer record").relay, kept);
    }
    world.goal_answer(&goal, 111, closer, up, ANSWER);
    let repair = resumed(&mut world, &repair, number);
    assert!(closer_row(&world, closer).expect("closer record").relay.open.is_none());
    assert!(!live_task(&world, goal.task).inbox.iter().any(|word| {
        word.from == tasks::Party::Task(closer) && word.words.starts_with(b"Your answer to question ")
    }));
    finish_repair(&mut world, &branch, &repair, raw::Check::Passed);
    wait_ended(&mut world, landing);
    assert!(matches!(row(&world, landing).change.state, change::State::Landed { .. }));
    wait_ended(&mut world, closer);
    world.close();
}
#[test]
fn a_closer_tells_its_goal_once_when_it_holds_an_answer_across_a_restart() {
    let (mut world, goal, _, closer, landing, repair) = repairing_landing();
    let (_, up) = ask(&mut world, goal.task, closer, landing, &repair);
    let batch = world.env.limits.tasks.batch;
    world.drain_cut();
    world.env.limits.tasks.batch = 1;
    restore_answer_with_earlier_words(&mut world, goal.task, closer, up, landing);
    world.restart_same();
    for _ in 0..STEPS {
        world.tick();
        if held_answer(&world, closer).is_some() {
            break;
        }
    }
    let held = held_answer(&world, closer).expect("the first step retains the answer");
    assert!(held.notified);
    let utc = held.since.utc_second();
    let time = core::str::from_utf8(&utc).expect("UTC second");
    let held_words =
        format!("Your answer to question {up} is held until this closer has message room; held since {time}.");
    let delivered_words = format!("Your answer to question {up}, held since {time}, is delivered to task {landing}.");
    let notices = answer_notices(&world, goal.task, closer);
    let [notice] = notices.as_slice() else { panic!("one held notice: {notices:?}") };
    assert_eq!(notice.words.as_ref(), held_words.as_bytes());
    assert_eq!((notice.at, &notice.kind), (held.since, &tasks::MessageKind::Words));
    assert!(live_task(&world, goal.task).notice_credits.is_empty(), "the held notice spends its kept room");

    world.env.limits.tasks.batch = batch;
    world.crash_restart(1);
    for _ in 0..STEPS {
        world.tick();
        if answer_notices(&world, goal.task, closer).len() >= 2 {
            break;
        }
    }
    let notices = answer_notices(&world, goal.task, closer);
    let [first, last] = notices.as_slice() else { panic!("held and delivered once each: {notices:?}") };
    assert_eq!(first.words.as_ref(), held_words.as_bytes());
    assert_eq!(last.words.as_ref(), delivered_words.as_bytes());
    assert_eq!(last.kind, tasks::MessageKind::Words);
    let answer = live_task(&world, landing)
        .inbox
        .iter()
        .find(|word| word.from == tasks::Party::Task(closer))
        .expect("the answer and delivery words commit together");
    assert_eq!(answer.words.as_ref(), ANSWER);
    assert!(matches!(answer.kind, tasks::MessageKind::Answer { .. }));
    assert_eq!(answer.at, last.at);
    assert!(closer_row(&world, closer).expect("closer record").relay.open.is_none());
    world.close();
}

fn held_answer(world: &World, closer: u64) -> Option<Held> {
    let Stands::Asked { held, .. } = closer_row(world, closer)?.relay.open.as_ref()?.stands else { return None };
    held
}

fn answer_notices(world: &World, goal: u64, closer: u64) -> Vec<&tasks::Word> {
    super::super::questions::replies(world, goal, closer)
        .into_iter()
        .filter(|word| word.words.starts_with(b"Your answer to question "))
        .collect()
}

fn restore_answer_with_earlier_words(world: &mut World, goal: u64, closer: u64, question: u64, landing: u64) {
    // The closer takes this whole prefix in one step. The earlier words spend
    // the batch's only slot; jig has spent the answer credit but kept the notice room.
    let mut task = Box::new(live_task(world, closer).clone());
    let mut header = world.store.header();
    let mut inbox = task.inbox.into_vec();
    for (from, kind, words) in [
        (landing, tasks::MessageKind::Words, b"Earlier words from the landing.".as_slice()),
        (goal, tasks::MessageKind::Answer { question }, ANSWER),
    ] {
        header.messages += 1;
        inbox.push(tasks::Word {
            forced: false,
            number: header.messages,
            from: tasks::Party::Task(from),
            kind,
            words: words.into(),
            at: world.env.wall,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        });
    }
    task.inbox = inbox.into_boxed_slice();
    task.last_message = header.messages;
    task.questions = Box::new([]);
    task.phase = tasks::Phase::Active(tasks::Active::Due);
    world.store.seed(
        Box::new([
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task))),
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
        ]),
        Box::new([]),
    );
}

#[test]
fn the_closer_links_its_landings_question_to_its_question_for_the_goal() {
    let (mut world, goal, _, closer, landing, repair) = repairing_landing();
    let (number, up) = ask(&mut world, goal.task, closer, landing, &repair);
    let relayed = closer_row(&world, closer).expect("closer row").relay.open.as_ref().expect("landing's question");
    super::super::goal_questions::assert_relay_link(&world, closer, relayed.number, up);
    super::super::goal_questions::assert_relay_link(&world, landing, number, relayed.number);
    let goal = controlling_goal(&mut world, &goal);
    world.goal_answer(&goal, 111, closer, up, ANSWER);
    resumed(&mut world, &repair, number);
    world.close();
}

fn finish_repair(world: &mut World, branch: &[u8], repair: &engine::Assignment, check: raw::Check) {
    let head = world.run_push_edit(repair, branch, b"repair", b"fixed", 1);
    status(world, head, check);
    finish_run(
        world,
        repair,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Repair".as_slice().into()),
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"repaired".as_slice().into(),
        },
    );
}

#[test]
fn a_restart_keeps_the_closers_question_and_relays_its_answer() {
    repair_asks(true);
}

#[test]
fn the_status_settlements_change_has_questions_up() {
    let (mut world, goal, _) = goal_world(true, true);
    let closer = make_closer(&mut world, &goal, 94);
    let job = close_job(&mut world);
    let tasks::Party::Task(change) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    assert!(closer_row(&world, closer).expect("closer record").close_changes.contains(&change));
    assert_eq!(row(&world, change).questions.route, change::Route::Up);
    world.close();
}
