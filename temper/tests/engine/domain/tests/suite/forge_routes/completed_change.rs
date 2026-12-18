//! Completed changes close delegates whose work no longer counts (domain/forge/change/README.md, 2).
use super::goal_landing::{ended, row};
use super::*;
use temper_engine_domain_forge_change as change;

const STEPS: u32 = 300;
const CHANNEL: Token = Token::new(7);

pub(super) fn acknowledge_cancel(world: &mut World, run: &engine::Assignment, reason: &[u8], parts: engine::Parts) {
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(world, run.task).phase, tasks::Phase::Closing(_)) {
            break;
        }
    }
    let tasks::Phase::Closing(closing) = &live_task(world, run.task).phase else {
        panic!("completed change must cancel its delegate: {:?}", live_task(world, run.task).phase)
    };
    let tasks::Ending::Cancelled { reason: heard, .. } = &closing.ending else {
        panic!("delegate must be cancelled: {closing:?}")
    };
    assert_eq!(heard.as_ref(), reason);
    assert_eq!(closing.stage, tasks::Stage::Run { attempt: run.attempt });
    // The scripted worker acknowledges the engine's cancel. Even a park terminal
    // closes this run and task; the test sends no cancel of its own.
    let event = world.protocol.answer(CHANNEL, run.task, run.attempt, 1, tasks::End::Parked, parts);
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if ended(world, run.task).is_some() {
            break;
        }
    }
    assert!(matches!(
        ended(world, run.task).expect("cancelled delegate ended").phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
}

#[test]
fn a_no_change_completion_cancels_its_live_delegate() {
    let (mut world, _, producer, branch) = change_world(false, 1000, None);
    let tasks::Party::Task(task) = live_task(&world, producer.task).requester else { panic!("change") };
    world.drain_cut();
    // Restore a completed forge snapshot while the core still owns the delegate.
    let mut completed = row(&world, task).clone();
    completed.change.state = change::State::NoChange { words: b"Nothing to settle.".as_slice().into() };
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
        record: forge_top::Stored::Change(Box::new(completed)),
    })));
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch),
            key: None,
        },
    })));
    acknowledge_cancel(&mut world, &producer, b"its change ended", engine::Parts::none());
    for _ in 0..STEPS {
        world.tick();
        if ended(&world, task).is_some() {
            break;
        }
    }
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words, .. })) =
        &ended(&world, task).expect("delegate terminal wakes no-change completion").phase
    else {
        panic!("change must offer its no-change result")
    };
    assert_eq!(words.as_ref(), b"Nothing to settle.");
    world.close();
}
