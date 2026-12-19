//! Completed changes close delegates whose work no longer counts.
use super::goal_landing::ended;
use super::*;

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
