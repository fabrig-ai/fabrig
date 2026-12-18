//! Paste: a person's key, its refusals and the hook repair.
use super::world::{FORGE, World, done, fail, stopped};
use crate::FakeHost;
use skein_fake_forge_domain::{self as fake, apps::Access};
use skein_forge::github::{document::Account, document::AppOwner, setup};
use skein_forge_setup::{
    github::Lacking,
    host::Plan,
    item::Item,
    plan::{Outcome, Stage, Why},
};
use skein_lib::List;

fn paste(world: &mut World, app: u64) -> skein_forge_setup::host::Event {
    world.play(Plan::Paste { forge: FORGE, app: app.try_into().expect("nonzero") })
}

/// App 1 made on GitHub, its key pasted, nothing kept.
fn world() -> World {
    let mut world = World::new();
    world.app(b"kit-app");
    world.set(Item::Pasted, FakeHost::key(1).expose());
    world
}

#[test]
fn paste_writes_the_identity_and_names_what_is_lacking() {
    let mut world = world();
    let owner = AppOwner { id: 1, login: b"ai".as_slice().into(), kind: Account::Organization };
    assert_eq!(done(paste(&mut world, 1)), Outcome::Lacking { lacking: Box::new([]), owner: Some(owner) });
    assert_eq!(world.reads().as_ref(), [Item::Pasted, Item::AppId, Item::User].as_slice());
    assert_eq!(world.writes().as_ref(), [Item::AppId, Item::AppSlug, Item::AppKey, Item::User].as_slice());
    assert_eq!(world.get(Item::AppKey), Some(FakeHost::key(1).expose()));
    assert_eq!(world.get(Item::User), Some(60_u64.to_le_bytes().as_slice()));
}

#[test]
fn paste_lacks_what_the_app_was_not_granted() {
    let mut world = world();
    let mut permissions = List::uncapped();
    for (name, _wanted) in setup::PERMISSIONS {
        let access = if name == b"issues" { Access::Read } else { Access::Admin };
        permissions.push((name.into(), access)).expect("room");
    }
    let mut events = List::uncapped();
    for name in setup::EVENTS {
        if name != b"push" {
            events.push(name.into()).expect("room");
        }
    }
    fake::set_app_grants(&mut world.domain, 1, permissions.into_boxed(), events.into_boxed()).expect("grants");
    let Outcome::Lacking { lacking, .. } = done(paste(&mut world, 1)) else { panic!("lacking") };
    let expected = [
        Lacking::Permission { name: b"issues".as_slice().into(), access: setup::Access::Write },
        Lacking::Event { name: b"push".as_slice().into() },
    ];
    assert_eq!(lacking.as_ref(), expected.as_slice());
}

#[test]
fn paste_refuses_what_is_not_a_key_and_another_apps_key() {
    let mut world = world();
    world.set(Item::Pasted, b"not a key");
    assert_eq!(stopped(paste(&mut world, 1)), fail(Stage::App, b"key", Why::KeyForm));
    world.set(Item::Pasted, FakeHost::key(2).expose());
    assert_eq!(stopped(paste(&mut world, 1)), fail(Stage::App, b"1", Why::Refused(401)));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn paste_refuses_a_kept_app_or_user_that_differs() {
    let mut world = world();
    world.set(Item::AppId, &2_u64.to_le_bytes());
    assert_eq!(stopped(paste(&mut world, 1)), fail(Stage::App, b"1", Why::OtherApp));
    world.forget(Item::AppId);
    world.set(Item::User, &61_u64.to_le_bytes());
    assert_eq!(stopped(paste(&mut world, 1)), fail(Stage::App, b"kit-app", Why::OtherUser));
    assert_eq!(world.writes().len(), 0);
    world.set(Item::User, &60_u64.to_le_bytes());
    done(paste(&mut world, 1));
}

#[test]
fn paste_sets_the_hook_only_when_it_repairs_it() {
    let mut world = world();
    fake::set_hook(&mut world.domain, 1, Some(b"https://elsewhere.invalid/".as_slice().into())).expect("hook");
    done(paste(&mut world, 1));
    assert_eq!(world.hook(1).as_deref(), Some(b"https://kit-app.invalid/".as_slice()));

    let mut given = super::world::given(FORGE);
    given.repair_hook = false;
    let mut world = World::with(given);
    world.app(b"kit-app");
    world.set(Item::Pasted, FakeHost::key(1).expose());
    fake::set_hook(&mut world.domain, 1, None).expect("hook");
    done(paste(&mut world, 1));
    assert_eq!(world.hook(1), None);
}
