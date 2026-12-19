//! Whole-change retention through stored rows and the forge's wall deadline.
use jig_domain_contract as contract;
use skein_lib::Wall;
use temper_engine_domain_forge::{
    self as forge,
    history::{HOUR_NS, Project},
};
use temper_engine_forge_world::{World, changes};

fn day(day: u64) -> Wall {
    Wall::from_nanos(day * 24 * HOUR_NS)
}
fn world(events: u64) -> World {
    let mut world = World::new(907);
    world.history_limits(14, events);
    world.adopt();
    for task in [51, 52, 53] {
        let mut row = changes::change_row();
        row.task = task;
        row.change.task = task;
        world.event(forge::Event::Change { row });
    }
    world.take_seen();
    world
}
fn project(world: &World) -> &Project {
    let Some(forge::Stored::HistoryProject(row)) = world.stored().get(&forge::Key::HistoryProject { project: 5 })
    else {
        panic!("project history")
    };
    row
}
fn numbers(world: &World, change: u64) -> Vec<u64> {
    world.history(change).iter().map(|event| event.number).collect()
}
fn gone(world: &World, change: u64, erased: &[u64]) {
    assert_eq!(numbers(world, change), []);
    for number in erased {
        assert!(!world.stored().contains_key(&forge::Key::HistoryEvent { project: 5, number: *number }));
        assert!(!world.stored().contains_key(&forge::Key::HistoryChange { project: 5, change, number: *number }));
        assert!(!world.stored().contains_key(&forge::Key::HistoryLanding { project: 5, landing: 61, number: *number }));
        assert!(!world.stored().contains_key(&forge::Key::HistoryLast { project: 5, change, number: *number }));
    }
}

fn forty() -> World {
    let mut world = world(40);
    world.history_rows(64);
    for _ in 0..40 {
        world.write_history(51, day(0), Some(61));
    }
    world.hold_history();
    world.write_history(52, day(0), None);
    world.answer_history(); // Last: A's snapshot ends at 40.
    world.answer_history(); // Change: its first 32, leaving the next page in flight.
    world
}

#[test]
fn restart_drops_the_page_in_flight_and_finishes_the_partial_change_on_the_hour() {
    let mut world = forty();
    assert_eq!(project(&world).kept, 9);
    world.restart();
    assert_eq!(project(&world).sweeping, Some(51));
    world.release_history(); // Answers from the old generation cannot erase the same page twice.
    world.history_hour(day(1));
    world.run_for(0);
    gone(&world, 51, &(1..=40).collect::<Vec<_>>());
    assert_eq!(numbers(&world, 52), [41]);
    assert_eq!((project(&world).kept, project(&world).sweeping), (1, None));
    world.history_hour(day(2));
    world.run_for(0);
    assert_eq!(project(&world).kept, 1);
}

#[test]
fn project_release_sweeps_every_change_and_survives_a_restart_midway() {
    let mut world = world(131_072);
    for _ in 0..40 {
        world.write_history(51, day(0), Some(61));
    }
    world.write_history(52, day(0), Some(61));
    world.hold_history();
    world.event(forge::Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: 5 })));
    assert!(project(&world).removing);
    world.answer_history();
    world.answer_history();
    assert_eq!((project(&world).kept, project(&world).sweeping), (9, Some(51)));
    world.restart();
    assert!(project(&world).removing);
    world.release_history();
    world.history_hour(day(1));
    world.run_for(0);
    gone(&world, 51, &(1..=40).collect::<Vec<_>>());
    gone(&world, 52, &[41]);
    assert_eq!(world.landing_history(61), []);
    assert!(!world.stored().contains_key(&forge::Key::HistoryProject { project: 5 }));
}
