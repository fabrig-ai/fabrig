//! A change amends its live producer.
use super::questions::{call, row};
use super::*;
use temper_engine_domain_world::fixtures::task_amendment;

const TICKS: u32 = 200;
const REASON: &[u8] = b"Widen to the CLI";

pub(super) fn amend(
    world: &mut World,
    requester: &engine::Assignment,
    change: u64,
    number: u64,
    words: Option<&[u8]>,
    dependency: Option<u64>,
) {
    let mut amendment = task_amendment(words, None, REASON);
    amendment.dependencies = dependency.map(|task| Box::new([task]) as Box<[u64]>);
    let revision = live_task(world, change).revisions.spec;
    let parameters = live_task(world, change).spec.parameters.clone();
    call(world, requester, number, engine::Tool::Amend { keep_parameters: true, target: change, revision, amendment });
    assert!(
        matches!(world.answers.last(), Some(engine::CallAnswer::Amended { .. })),
        "amended: {:?}; errors: {:?}",
        world.answers,
        world.call_errors
    );
    assert_eq!(live_task(world, change).spec.parameters, parameters);
    for _ in 0..TICKS {
        world.tick();
        if live_task(world, change).inbox.is_empty() && world.store.pending.is_empty() {
            return;
        }
    }
    panic!("the change takes its amendment: {:?}; {:?}", live_task(world, change), row(world, change));
}
