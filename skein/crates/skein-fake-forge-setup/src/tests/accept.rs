//! Accept: the sorted set, a missing installation and a revoked key.
use super::world::{FORGE, World, done, fail, stopped};
use skein_fake_forge_domain::{self as fake, apps::Reach};
use skein_forge_setup::{
    host::Plan,
    item::{self, Item},
    plan::{Outcome, Stage, Why},
};
use skein_lib::Secret;

fn accept(world: &mut World, installation: u64) -> skein_forge_setup::host::Event {
    let installation = installation.try_into().expect("nonzero");
    world.play(Plan::Accept { forge: FORGE, installation, state: None })
}

/// App 1 kept, installed on `ai` three times.
fn world() -> World {
    let mut world = World::new();
    world.app(b"kit-app");
    world.keep(1);
    for _ in 0_u8..3 {
        fake::install(&mut world.domain, 1, 1, Reach::All).expect("installed");
    }
    world
}

#[test]
fn accept_keeps_the_set_sorted_and_distinct() {
    let mut world = world();
    assert_eq!(done(accept(&mut world, 3)), Outcome::Nothing);
    assert_eq!(done(accept(&mut world, 1)), Outcome::Nothing);
    assert_eq!(world.get(Item::Accepted), Some(item::accepted_item(&[1, 3]).expose()));
    let read = [Item::AppId, Item::AppKey, Item::Accepted, Item::AppId, Item::AppKey, Item::Accepted];
    assert_eq!(world.reads().as_ref(), read.as_slice());
    // One already accepted writes nothing more.
    let writes = world.writes().len();
    assert_eq!(done(accept(&mut world, 3)), Outcome::Nothing);
    assert_eq!(world.writes().len(), writes);
    assert_eq!(world.get(Item::Accepted), Some(item::accepted_item(&[1, 3]).expose()));
}

#[test]
fn an_unknown_installation_or_another_apps_is_missing() {
    let mut world = world();
    world.app(b"other-app");
    fake::install(&mut world.domain, 2, 1, Reach::All).expect("installed");
    assert_eq!(stopped(accept(&mut world, 99)), fail(Stage::Installation, b"99", Why::Missing));
    assert_eq!(stopped(accept(&mut world, 4)), fail(Stage::Installation, b"4", Why::Missing));
    assert_eq!(world.get(Item::Accepted), None);
}

#[test]
fn a_revoked_key_is_refused() {
    let mut world = world();
    fake::revoke_key(&mut world.domain, 1).expect("an App");
    assert_eq!(stopped(accept(&mut world, 1)), fail(Stage::Installation, b"1", Why::Refused(401)));
    assert_eq!(world.get(Item::Accepted), None);
}

#[test]
fn another_apps_key_is_refused_and_a_foreign_key_cannot_sign() {
    let mut world = world();
    world.set(Item::AppKey, crate::FakeHost::key(2).expose());
    assert_eq!(stopped(accept(&mut world, 1)), fail(Stage::Installation, b"1", Why::Refused(401)));
    world.set(Item::AppKey, Secret::new(b"\x30\x03\x02\x01\x07".as_slice().into()).expose());
    assert_eq!(stopped(accept(&mut world, 1)), fail(Stage::App, b"key", Why::KeyForm));
}
