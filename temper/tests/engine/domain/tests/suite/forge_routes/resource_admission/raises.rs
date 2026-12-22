//! The service face offers raised figures only after the root's durable word.
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_world::observed_run::ObservedRun;

fn raise(world: &mut World, figure: u32) {
    use jig_domain_core::settings as s;
    temper_engine_domain_world::kinds::commit_limits(
        world,
        51,
        &[s::Override {
            name: b"forge.entries".as_slice().into(),
            value: u64::from(figure),
            reason: b"room for held work".as_slice().into(),
        }],
    );
    world.env.limits.forge.entries = figure;
    // This world plays the service, whose decision is tested in the component.
    world.send(engine::Event::LimitsRaised);
}

fn producer(world: &mut World, after: usize, task: u64) -> ObservedRun {
    for _ in 0..STEPS {
        world.tick();
        if let Some(run) = world
            .assigned
            .iter()
            .skip(after)
            .find(|run| live_task(world, run.task).requester == tasks::Party::Task(task))
        {
            return run.clone();
        }
    }
    panic!("the released procedure assigns its producer: {:?}", live_task(world, task));
}

fn fill_outbox(world: &mut World, chat: &engine::Assignment) {
    let before = world.assigned.len();
    let engine::CallAnswer::Delegated(made) = super::super::change_tool::change(world, chat, 94, None, b"First fix")
    else {
        panic!("first change")
    };
    let first = made[0].task;
    let run = producer(world, before, first);
    world.hold_write_answers = Some(HoldWrite::All);
    let branch = row(world, first).branch.clone();
    super::super::change_tool::deliver_change(world, &run, &branch, b"First fix");
    for _ in 0..STEPS {
        if !world.held_write_answers.is_empty() {
            break;
        }
        world.tick();
    }
    assert!(!world.held_write_answers.is_empty(), "the first outbox entry stays in flight");
}

fn check_outbox_wait(world: &World, task: u64) {
    use jig_domain_core::{Bound, Unbounded, WaitKind, WaitObject};
    use skein_world::inspect::Moment;
    use temper_client_protocol_wire::waits::THING_ENTRY;

    let core = test_access::core(world.root.test_engine());
    let row = live_task(world, task);
    let [number] = *world.root.forge().inspection_entries() else { panic!("one holder fills this outbox") };
    let entry = world.root.forge().inspection_entry(number).expect("holder");
    let waits = core.inspection_wait_records(row);
    let wait = waits.iter().find(|wait| wait.kind == WaitKind::Room).expect("forge room report reached the core");
    let WaitObject::Procedure { things, .. } = &wait.object else { panic!("procedure object") };
    assert_eq!(things.len(), 1);
    assert_eq!(things.as_slice()[0].what, THING_ENTRY);
    assert_eq!(things.as_slice()[0].number, number);
    assert_eq!(things.as_slice()[0].owner, Some(entry.task));
    assert_eq!(wait.bound, Bound::None(Unbounded::Behind(entry.task)));
    jig_inspect::records(core, Moment { seed: 91, at: world.env.now, iteration: 0 }, world.env.wall)
        .expect("the core's records pass with a change waiting on the outbox");
}

#[test]
fn an_entries_raise_resumes_held_work_without_restart() {
    let owner = forge_top::user_key(1, 7_u64);
    let mut configured = branch_owner_world();
    configured.env.limits.forge.entries = 1;
    let world = configured.with_settings_owner(&owner);
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = temper_engine_domain_world::forge_routes::change_method(
        world,
        temper_engine_domain_world::forge_routes::ChangeOwner::Untracked,
        false,
        bound,
    );
    world.send(protocol::hello_slots(CHANNEL, SLOTS, Box::new([])));
    let chat = super::owner(&mut world, 92);
    fill_outbox(&mut world, &chat);
    let engine::CallAnswer::Delegated(made) =
        super::super::change_tool::change(&mut world, &chat, 93, None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    let mut delivered = false;
    let before = world.assigned.len();
    for _ in 0..STEPS {
        world.tick();
        if row(&world, task).room.is_some() {
            break;
        }
        if !delivered
            && let Some(producer) = world
                .assigned
                .iter()
                .skip(before)
                .find(|run| live_task(&world, run.task).requester == tasks::Party::Task(task))
                .cloned()
        {
            world.hold_write_answers = Some(HoldWrite::All);
            let branch = row(&world, task).branch.clone();
            super::super::change_tool::deliver_change(&mut world, &producer, &branch, b"Small fix");
            delivered = true;
        }
    }
    assert!(row(&world, task).room.is_some(), "a full outbox waits for room without a limit hold");
    assert!(world.root.forge_limit_holds().is_empty());
    check_outbox_wait(&world, task);
    raise(&mut world, 2);
    for _ in 0..STEPS {
        if world.store.change(task).is_some_and(|row| row.room.is_none()) {
            break;
        }
        world.tick();
    }
    assert!(row(&world, task).room.is_none(), "a raise resumes waiting work without room freeing");
    world.hold_write_answers = None;
    for answer in std::mem::take(&mut world.held_write_answers) {
        world.send(answer);
    }
    for _ in 0..STEPS {
        if matches!(row(&world, task).change.state, change_step::State::Landed { .. }) {
            break;
        }
        world.tick();
    }
    assert!(
        matches!(row(&world, task).change.state, change_step::State::Landed { .. }),
        "held work completes: {:?}",
        row(&world, task)
    );
    for _ in 0..STEPS {
        if world.merges == 2 {
            break;
        }
        world.tick();
    }
    assert_eq!(world.merges, 2, "both outbox writers finish before the restart oracle");
    world.close();
}
