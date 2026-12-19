//! A lost update is made again and holds no one. The hold at the bound and its words, its release and the new tip
//! after a moved base are the forge's unit tests (`update_turn`, `an_updates_hold_names_the_last_lost_writes_account_or_the_spent_allowance`).
use super::early_start::{make, observe_push, push, stop};
use super::light_rules::change_row;
use super::reviews::next_assignment;
use super::update_first::{finish, goal_world_stall, status};
use super::*;
use temper_engine_domain_forge_change as change;

// At 100 ms a tick, this covers three updates of three ten-second write lifetimes,
// their fresh reads and durable routing, without changing the shared fixture's limits.
const STEPS: u32 = 3000;

fn update_writes(world: &World) -> usize {
    world.writes.iter().filter(|write| matches!(write, skein_forge::api::Write::Update { .. })).count()
}

fn move_base(world: &mut World, goal: &engine::Assignment, branch: &[u8]) -> u64 {
    world.run_push_edit(goal, branch, b"other", b"base moved", 1)
}

fn pending_update(stall: Option<Duration>) -> (World, engine::Assignment, u64, u64, u64, Box<[u8]>) {
    let (mut world, goal, branch, main) = goal_world_stall(true, stall);
    let task = make(&mut world, &goal, b"Add change", &[]);
    let producer = next_assignment(&mut world, 1);
    let head = push(&mut world, &producer, main, b"change");
    status(&mut world, head, raw::Check::Pending);
    let base = move_base(&mut world, &goal, &branch);
    observe_push(&mut world, &producer);
    finish(&mut world, &producer);
    for _ in 0..STEPS {
        world.tick();
        assert_not_held(&world, task);
        if world.store.pending.front().is_some_and(|(_, writes)| {
            writes.iter().any(|write| {
                matches!(write,
            engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(),
                forge_top::Stored::Entry { entry, .. } if entry.task == task
                    && matches!(entry.effect.write, skein_forge::api::Write::Update { .. })
                    && entry.attempt.is_some()))
            })
        }) {
            break;
        }
    }
    assert!(matches!(change_row(&world, task).change.state, change::State::Updating { .. }));
    assert_eq!(update_writes(&world), 0, "loss injection precedes the update's send");
    (world, goal, task, head, base, branch)
}

fn assert_not_held(world: &World, task: u64) {
    assert!(!matches!(live_task(world, task).phase, tasks::Phase::Held { .. }), "{:?}", live_task(world, task).phase);
    assert!(!matches!(change_row(world, task).change.state, change::State::Held { .. }));
}

fn checking(world: &mut World, task: u64, before: u64, count: u32) -> u64 {
    for _ in 0..STEPS {
        world.tick();
        assert_not_held(world, task);
        if matches!(change_row(world, task).change.state, change::State::Checking { .. }) {
            break;
        }
    }
    let row = change_row(world, task);
    let change::State::Checking { head } = row.change.state else { panic!("updated head checking: {row:?}") };
    let updated = world.fake.branch(b"org/repo", &row.branch).expect("updated branch");
    assert_ne!(updated, before);
    assert_eq!(head, translate::commit(updated));
    assert_eq!(row.change.updates, count);
    updated
}

fn assert_contains(world: &mut World, head: u64, base: u64) {
    let raw::Answer::Comparison { contains_base, .. } =
        world.external(1, raw::Op::Read(raw::Read::Compare { base, head, page: 1, limit: 10 }))
    else {
        panic!("updated ancestry")
    };
    assert!(contains_base);
}

#[test]
fn a_lost_update_is_made_again_and_holds_no_one() {
    assert_eq!(
        forge_top::effect_shape(11),
        Some((forge_top::EffectForm::Transition, forge_top::Recovery::Idempotent)),
        "jig's class must permit the update's recovery"
    );
    let (mut world, goal, task, head, base, _) = pending_update(None);
    world.lose_writes = 1;
    let updated = checking(&mut world, task, head, 1);
    assert_eq!(update_writes(&world), 2);
    assert_contains(&mut world, updated, base);
    stop(&mut world, &goal);
}
