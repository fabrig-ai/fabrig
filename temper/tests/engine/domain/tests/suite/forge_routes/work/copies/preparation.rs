//! A copy's first workspace depends on both worker readiness and confirmed refs.
use super::*;
use jig_domain_core::engine::store as engine_store;
use temper_engine_domain_world::observed_run::ObservedRun;

const BLOCKER: u8 = 180;
const CHAT: u8 = 181;
const BRANCHES: u32 = 5; // Landing plus the two refs for each chat.

fn start(world: &mut World, key: u8) -> u64 {
    started(begin_chat(world, key, chat_request()), b"chat").0
}

fn wait_for_ref(world: &mut World) {
    for _ in 0..BOUND {
        if !world.held_write_answers.is_empty() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.held_write_answers.len(), 1, "one held copy creation answer");
}

fn confirm_ref(world: &mut World) {
    assert_eq!(world.held_write_answers.len(), 1);
    world.events.extend(world.held_write_answers.drain(..));
}

fn held_index(world: &mut World) -> engine::Event {
    for _ in 0..BOUND {
        if let Some(at) = world.events.iter().position(|event| {
            matches!(event, engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded {
                result: engine_store::Answer::Rows(engine_store::Rows::Records { records, .. }), ..
            })) if records.is_empty())
        }) {
            return world.events.remove(at).expect("cold notes index answer");
        }
        world.tick();
    }
    panic!("the first turn did not load its notes index");
}

fn assert_waiting(world: &World, task: u64, active: tasks::Active) {
    let row = live_task(world, task);
    assert_eq!(row.phase, tasks::Phase::Active(active));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(row.retry_notice().is_none());
    assert!(!world.assigned.iter().any(|run| run.task == task));
}

fn assert_first_copy(world: &World, run: &ObservedRun) {
    let task = run.task;
    assert_eq!(world.assigned.iter().filter(|given| given.task == task).count(), 1);
    let [item] = run.workspace.repositories.as_ref() else { panic!("one home checkout") };
    let row = copy(world, task);
    let checkout = item.copy.as_ref().expect("writable copy checkout");
    let push = format!("temper/{task}/p{task}");
    let offer = format!("temper/{task}/o{task}");
    assert_eq!(item.start, engine::ForgeStart::Commit(row.copy_head));
    assert_eq!(item.push.as_deref(), Some(push.as_bytes()));
    assert_eq!(item.save.as_deref(), Some(push.as_bytes()));
    assert_eq!(checkout.offer.as_ref(), offer.as_bytes());
    assert_eq!(checkout.offer_head, row.offer_head);
    assert_eq!(item.pin, Some(row.base));
    let grants = &run.charter().grants;
    assert!(grants.tools.modify && grants.save && grants.deliver.is_some());
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    FullBeforePlan,
    FullAfterPlan,
    RoomThroughout,
}

#[test]
fn a_copy_waits_for_worker_room_and_both_confirmed_refs() {
    for order in [Order::FullBeforePlan, Order::FullAfterPlan, Order::RoomThroughout] {
        let mut world = World::configured_stock_limits_with(
            &goal_branch::stock_defaults(),
            &stock::box_model(),
            &temper_engine_domain_world::forge_routes::box_limits(),
            StoryLimits { forge_branches: Some(BRANCHES), ..StoryLimits::default() },
        );
        world.fake_env.limits.limits.files = 16;
        world.fake_env.limits.limits.content_bytes = 2048;
        let mut world = adopted(world);
        world.send(protocol::hello_with(CHANNEL, 0, 1, stock_bounds(), Box::new([])));
        world.hold_write_answers = Some(HoldWrite::All);
        let blocker = if order == Order::RoomThroughout {
            None
        } else {
            let task = start(&mut world, BLOCKER);
            wait_for_ref(&mut world);
            confirm_ref(&mut world);
            wait_for_ref(&mut world);
            world.advance_ticks(20);
            assert_waiting(&world, task, tasks::Active::Preparing);
            assert!(world.root.forge().copy_waiting(task));
            Some(task)
        };
        world.defer_note_answers = order == Order::FullBeforePlan;
        let task = start(&mut world, CHAT);
        let notes = (order == Order::FullBeforePlan).then(|| held_index(&mut world));
        if blocker.is_none() {
            wait_for_ref(&mut world);
            confirm_ref(&mut world);
            wait_for_ref(&mut world);
        }
        world.advance_ticks(20);
        assert_waiting(&world, task, tasks::Active::Preparing);
        assert!(world.root.forge().copy_waiting(task));
        assert!(world.assigned.is_empty(), "the slot was free for activation: {order:?}");

        let occupying = blocker.map(|blocker| {
            confirm_ref(&mut world);
            let run = first_turn(&mut world, blocker);
            assert!(world.root.forge().copy_waiting(task));
            assert_waiting(&world, task, tasks::Active::Preparing);
            run
        });
        if let Some(notes) = notes {
            world.defer_note_answers = false;
            world.send(notes);
            world.advance_ticks(20);
            assert_waiting(&world, task, tasks::Active::Due);
            assert!(world.root.forge().copy_waiting(task), "capacity was checked before either confirmation");
        }

        wait_for_ref(&mut world);
        world.release_write_answers();
        if let Some(run) = occupying {
            for _ in 0..BOUND {
                if !world.root.forge().copy_waiting(task)
                    && live_task(&world, task).phase == tasks::Phase::Active(tasks::Active::Due)
                {
                    break;
                }
                world.tick();
            }
            assert!(
                !world.root.forge().copy_waiting(task),
                "both refs confirmed while the worker is full: {order:?}; phase={:?}, writes={:?}",
                live_task(&world, task).phase,
                world.writes
            );
            assert_waiting(&world, task, tasks::Active::Due);
            assert_eq!(world.assigned.len(), 1, "the blocker still occupies the worker: {order:?}");
            reply(&mut world, &run, engine::Parts::none());
        }
        let first = first_turn(&mut world, task);
        assert_first_copy(&world, &first);
        reply(&mut world, &first, engine::Parts::none());
        world.close();
    }
}

#[test]
fn a_confirmed_copy_without_modification_permission_is_held() {
    let mut defaults = goal_branch::stock_defaults();
    let implementer = defaults.charters.iter_mut().find(|charter| charter.number == 2).expect("implementer");
    assert!(implementer.policy.inspect);
    implementer.policy.modify = false;
    let mut world = adopted(unadopted_with(&defaults));
    host_stock(&mut world);
    let task = start(&mut world, CHAT);
    for _ in 0..BOUND {
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }) {
            break;
        }
        world.tick();
    }
    assert!(!world.root.forge().copy_waiting(task));
    let _confirmed = copy(&world, task);
    assert_eq!(world.assigned.len(), 0, "a required write cannot start read-only");
    let row = live_task(&world, task);
    let tasks::Phase::Held { why: tasks::Hold::Effects, source: Some(source), .. } = &row.phase else {
        panic!("the confirmed copy should fail workspace preparation: {:?}", row.phase);
    };
    assert!(matches!(source.as_ref(), tasks::HoldSource::Preparation { .. }));
    world.close();
}
