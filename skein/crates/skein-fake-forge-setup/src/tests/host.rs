//! The host's own requests: forges, busy runs and closing.
use super::world::{FORGE, World, done, fail, forge, given, needs, stopped};
use skein_forge_setup::{
    host::{Event, Plan, Request},
    item::{self, Item},
    plan::{Outcome, Stage, Why},
};

fn reconcile() -> Plan {
    Plan::Reconcile { forge: FORGE, adopted: Box::new([]) }
}
fn reachable() -> Plan {
    Plan::Reachable { forge: FORGE, installation: Some(1), page: 1.try_into().expect("nonzero") }
}

#[test]
fn a_second_writing_run_on_a_forge_is_busy_but_a_read_is_not() {
    let mut world = World::new();
    world.app(b"kit-app");
    world.keep(1);
    world.set(Item::Accepted, item::accepted_item(&[]).expose());
    let first = world.begin(reconcile());
    // The first waits for its owner's read; a second writing run is turned away.
    world.begin(Plan::Install { forge: FORGE });
    assert!(needs(world.up.pop(), first));
    let failure = stopped(world.up.pop().expect("the second's stop"));
    assert_eq!(failure, fail(Stage::App, b"install", Why::Busy));
    assert!(world.up.is_empty());
    // A read has the forge to itself; a second read does not.
    let third = world.begin(reachable());
    assert!(needs(world.up.pop(), third));
    world.begin(reachable());
    assert_eq!(stopped(world.up.pop().expect("a stop")), fail(Stage::App, b"reachable", Why::Busy));
}

#[test]
fn a_finished_run_frees_the_forge() {
    let mut world = World::new();
    world.set(Item::AppSlug, b"kit-app");
    done(world.play(Plan::Install { forge: FORGE }));
    done(world.play(Plan::Install { forge: FORGE }));
}

#[test]
fn a_plan_for_a_forgejo_or_an_unknown_forge_stops_unexpected() {
    let mut world = World::new();
    let failure =
        stopped(world.play(Plan::Reachable { forge: 9, installation: None, page: 1.try_into().expect("nonzero") }));
    assert_eq!(failure.step, Stage::Admin);
    assert_eq!(failure.why, Why::Unexpected);
    let failure =
        stopped(world.play(Plan::Reachable { forge: FORGE, installation: None, page: 1.try_into().expect("nonzero") }));
    assert_eq!(failure, fail(Stage::Installation, b"none", Why::Unexpected));
    let check = Plan::Check { forge: FORGE };
    assert_eq!(stopped(world.play(check)), fail(Stage::App, b"check", Why::Unexpected));
}

#[test]
fn removing_a_forge_ends_its_runs_and_close_answers_closed() {
    let mut world = World::new();
    world.app(b"kit-app");
    world.keep(1);
    let run = world.begin(reconcile());
    assert!(needs(world.up.pop(), run));
    world.request(Request::Remove { forge: FORGE });
    assert_eq!(stopped(world.up.pop().expect("a stop")), fail(Stage::App, b"reconcile", Why::Down));
    world.request(Request::Answer { run, answer: skein_forge_setup::host::Answer::Read(None) });
    assert!(world.up.is_empty());
    // The forge is gone until it is added again.
    let end = world.play(Plan::Install { forge: FORGE });
    assert_eq!(stopped(end).step, Stage::Admin);
    world.request(Request::Add(forge(given(FORGE))));
    world.set(Item::AppSlug, b"kit-app");
    let Outcome::Install { .. } = done(world.play(Plan::Install { forge: FORGE })) else { panic!("a link") };
    world.request(Request::Close);
    assert_eq!(world.up.pop(), Some(Event::Closed));
    world.request(Request::Abort);
    assert!(world.up.is_empty());
}
