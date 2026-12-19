//! A goal's tier checks its branch while changes keep landing: the forge step's `tests::tiers::goals` and the kit's
//! `a_goals_tier_tells_its_goal_the_red_of_its_branch` tell it. What stays here is what other worlds' modules read:
//! the worker's offer of its slots and the reading of a goal's inbox.
use super::*;
use temper_engine_domain_world::tier_runs::task;

pub(super) fn adopt_and_offer(world: &mut World, slots: u32) {
    world.adopt();
    let mut hello = protocol::hello_slots(Token::new(7), slots, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.jobs = Box::new([temper_engine_service_vocabulary::limits::close_bound()]);
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    worker.bounds.inbox = world.env.limits.tasks.inbox_messages;
    world.send(hello);
}

/// Consume the inbox through the windows delivered to this run.
pub(super) fn read_messages(world: &mut World, goal: &engine::Assignment) -> (Option<u64>, u32) {
    world.until(Until::Ready);

    let mut turns = task(world, goal.task).turn();
    let mut taken = delivered_through(world, goal);
    for _ in 0..world.env.limits.tasks.inbox_messages {
        if task(world, goal.task).inbox.is_empty() {
            break;
        }
        // Read only words the worker received, opening the next bounded inbox window.
        taken = delivered_through(world, goal);
        turns += 1;
        world.send(protocol::turn(Token::new(7), goal.task, goal.attempt, turns, 0, taken, b"Await the goal tier"));
        world.until(Until::Ready);
    }
    (taken, turns)
}

fn delivered_through(world: &World, goal: &engine::Assignment) -> Option<u64> {
    goal.messages
        .iter()
        .map(|word| word.number)
        .chain(world.delivered_messages.get(&(goal.task, goal.attempt)).into_iter().flatten().copied())
        .max()
}
