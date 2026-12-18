//! A change amends its live producer (temper/docs/design/domain/forge/change/questions.md, 1).
use super::questions::{call, finish_producing, make_change, next_producer, plan_world_with_limits, replies, row};
use super::*;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_world::fixtures::task_amendment;

const TICKS: u32 = 200;
const CALL: u64 = 94;
const WORDS: &[u8] = b"Include the command line";
const REASON: &[u8] = b"Widen to the CLI";

fn plan_world() -> (World, engine::Assignment) {
    // A batch of two gives a 256-byte message bound, enough for the whole reason form.
    plan_world_with_limits(None, &StoryLimits { batch: Some(2), ..StoryLimits::default() }, false)
}

fn up_world() -> (World, engine::Assignment, u64, engine::Assignment) {
    let (mut world, requester) = plan_world();
    let change = make_change(&mut world, &requester, CALL - 1);
    let producer = next_producer(&mut world, change);
    world.until(Until::Ready);
    (world, requester, change, producer)
}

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

#[test]
fn dependencies_alone_leave_the_producer_unamended() {
    let (mut world, requester, change, producer) = up_world();
    let original = live_task(&world, producer.task).spec.clone();
    let revision = live_task(&world, producer.task).revisions.spec;
    let dependency = make_change(&mut world, &requester, CALL);
    amend(&mut world, &requester, change, CALL + 1, None, Some(dependency));
    assert_eq!(live_task(&world, change).waiting_on.as_ref(), &[dependency]);
    assert!(live_task(&world, change).inbox.is_empty(), "the amendment was taken");
    assert_eq!(live_task(&world, producer.task).revisions.spec, revision);
    assert_eq!(live_task(&world, producer.task).spec, original);
    assert!(
        !replies(&world, producer.task, change)
            .iter()
            .any(|message| matches!(message.kind, tasks::MessageKind::Amendment { .. }))
    );
}

#[test]
fn an_amendment_after_production_goes_on_without_amending_a_producer() {
    let (mut world, requester) =
        plan_world_with_limits(None, &StoryLimits { batch: Some(2), ..StoryLimits::default() }, true);
    let change = make_change(&mut world, &requester, CALL - 1);
    let producer = next_producer(&mut world, change);
    finish_producing(&mut world, change, &producer);
    for _ in 0..TICKS {
        world.tick();
        if matches!(row(&world, change).change.state, State::Checking { .. }) && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(
        matches!(row(&world, change).change.state, State::Checking { .. }),
        "checking: {:?}",
        row(&world, change).change.state
    );
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(producer.task)));
    let ended = world.store.rows.get(&key).expect("producer ended").clone();
    amend(&mut world, &requester, change, CALL, Some(WORDS), None);
    assert_eq!(world.store.rows.get(&key), Some(&ended));
    assert!(live_task(&world, change).inbox.is_empty(), "the amendment step commits");
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Active(_)));
    assert!(matches!(row(&world, change).change.state, State::Checking { .. }));
    assert!(!world.assigned.iter().any(|run| run.task == producer.task && run.attempt > producer.attempt));
}
