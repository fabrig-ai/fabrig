//! Repair holdings.
use super::super::super::copy_holding_checks::Held;
use super::*;
use forge_top::{FindingHolding, HoldingState};

fn holding(world: &World, task: u64) -> &FindingHolding {
    &copy(world, task).repair_holding.as_ref().expect("repair holding").holding
}

fn subject(change: u64) -> Held {
    Held { subject: format!("repair of change {change}"), record: holding }
}

fn release(world: &mut World, change: u64) -> engine::Assignment {
    let revision = live_task(world, change).revisions.hold;
    assigned_chat(
        world,
        187,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task: change, revision, again: None },
        ),
    )
}

fn offered() -> (World, engine::Assignment, u64) {
    let mut world = unadopted();
    // Leave room to observe two reminder alarms without hitting the change's stall bound.
    world.env.limits.forge.change_policy.stall = Duration::from_secs(2 * 60 * 60);
    let (mut world, holder, change, _) = held_chat_in(world);
    world.fake_env.limits.latency_min = Duration::ZERO;
    world.fake_env.limits.latency_max = Duration::ZERO;
    let run = release(&mut world, change);
    assert_eq!(holder, run.task);
    (world, run, change)
}

fn assert_settled(world: &World, task: u64, change: u64) {
    let holding = holding(world, task);
    assert_eq!(holding.state, HoldingState::Settled);
    assert!(holding.due.is_none());
    assert!(subject(change).jig(world, task).is_none(), "jig's offer is gone");
}

#[test]
fn closing_the_chat_settles_its_repair_before_returning_the_change() {
    let (mut world, run, change) = offered();
    let task = run.task;
    assert_eq!(holding(&world, task).state, HoldingState::Delivered);
    assert!(subject(change).jig(&world, task).is_some());
    world.send(protocol::up(CHANNEL, host::LinkUp::Draining, engine::Parts::none()));
    super::super::super::park_after_turn(&mut world, &run, None, 0);
    world.until(Until::Ready);
    world.send(protocol::lost(CHANNEL));
    world.until(Until::Ready);
    super::super::super::request_cancel(&mut world, task, 189);
    let mut settled = false;
    for _ in 0..BOUND {
        world.tick();
        if !settled
            && world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(task)))
            && holding(&world, task).state == HoldingState::Settled
        {
            assert_settled(&world, task, change);
            settled = true;
        }
        if world.store.change(change).is_some_and(|row| matches!(row.delegate, Some((_, change::Delegate::Repair(_)))))
        {
            break;
        }
    }
    assert!(settled, "closing commits settlement before erasing the copy");
    let returned = world.store.change(change).expect("the handed change stays open");
    assert!(matches!(returned.delegate, Some((_, change::Delegate::Repair(_)))));
    world.close();
}
