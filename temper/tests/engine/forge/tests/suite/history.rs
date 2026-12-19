//! History reads through the scripted root's durable rows.
use skein_lib::Wall;
use temper_engine_domain_forge::{
    self as forge,
    history::{Cursor, HOUR_NS, Of, Query, Reply},
};
use temper_engine_forge_world::{World, changes, landings};

fn world() -> World {
    let mut world = World::new(902);
    world.adopt();
    for task in [51, 52] {
        let mut row = changes::change_row();
        row.task = task;
        row.change.task = task;
        world.event(forge::Event::Change { row });
    }
    world.take_seen();
    world
}
fn query(of: Of) -> Query {
    Query { project: 5, of, since: None, until: None, after: None }
}
fn wall(hour: u64) -> Wall {
    Wall::from_nanos(hour * HOUR_NS)
}
fn page(reply: Reply) -> (Vec<u64>, Option<Cursor>, u64) {
    let Reply::Page { events, after, upper, .. } = reply else { panic!("history page, got {reply:?}") };
    (events.iter().map(|event| event.number).collect(), after, upper)
}

#[test]
fn change_history_keeps_order_and_missing_rows_across_restarts() {
    let mut world = world();
    let numbers = |world: &World, task| world.history(task).iter().map(|event| event.number).collect::<Vec<_>>();
    assert_eq!(numbers(&world, 51), Vec::<u64>::new());
    for task in [51, 52, 51, 51] {
        world.write_history(task, wall(10), None);
    }
    assert_eq!(numbers(&world, 51), [1, 3, 4]);
    assert_eq!(numbers(&world, 52), [2]);
    let before = world.history(51);
    world.restart();
    assert_eq!(world.history(51), before);
    // An index without an event, or an event without an index, is not history.
    world.erase_history_event(5, 3);
    world.erase_history_row(&forge::Key::HistoryChange { project: 5, change: 51, number: 4 });
    assert_eq!(numbers(&world, 51), [1]);
    world.restart();
    assert_eq!(numbers(&world, 51), [1]);
    world.write_history(51, wall(11), None);
    assert_eq!(numbers(&world, 51), [1, 5]);
    assert_eq!(numbers(&world, 52), [2]);
}

#[test]
fn evicted_change_and_erased_landing_keep_their_history() {
    let mut world = world();
    world.write_history(51, wall(10), Some(61));
    world.evict_history_change(51, 2);
    assert!(!world.stored().contains_key(&forge::Key::ChangeHot(51)));
    let mut row = changes::change_row();
    row.pull = Some(1);
    world.keep_history_landing(landings::landing_row(&row));
    world.erase_history_row(&forge::Key::Landing(61));
    world.restart();
    assert_eq!(page(world.history_reply(1, query(Of::Change(51)))), (vec![1], None, 1));
    assert_eq!(page(world.history_reply(2, query(Of::Landing(61)))), (vec![1], None, 1));
}
