//! Shared producer completion and durable delegate inspection.
use super::super::*;
use temper_engine_domain_world::observed_run::ObservedRun;

pub(crate) const OWNER: u64 = 1;
pub(crate) const PUSHER: u64 = 2;
const CHANNEL: Token = Token::new(7);
const ANSWER: u64 = 5;
const CONNECTOR: u16 = 0;
const CHANGE_KIND: u16 = 2;
const DELEGATE_INDEX: usize = 2;
const MAX_TICKS: u32 = 200;

pub(crate) fn answer_producer(world: &mut World, producer: &engine::Assignment) {
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        ANSWER,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: CONNECTOR,
                kind: CHANGE_KIND,
                resource: temper_engine_domain_forge::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: Box::from(&b"pushed"[..]),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
}

pub(crate) fn next_delegate(world: &mut World) -> ObservedRun {
    for _ in 0..MAX_TICKS {
        world.tick();
        if let Some(assignment) = world.assigned.get(DELEGATE_INDEX) {
            return assignment.clone();
        }
    }
    panic!("the change did not assign its next delegate");
}
