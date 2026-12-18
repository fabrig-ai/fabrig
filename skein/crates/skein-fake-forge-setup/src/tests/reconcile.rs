//! Reconcile: what is lacking, the pruned set and the repaired hook.
use super::world::{FORGE, World, done, fail, stopped};
use skein_fake_forge_domain::{
    self as fake,
    apps::{Access, Reach},
};
use skein_forge::github::{document::Account, document::AppOwner, setup};
use skein_forge_setup::{
    github::Lacking,
    host::Plan,
    item::{self, Item},
    plan::{Outcome, Stage, Why},
};
use skein_lib::List;

fn reconcile(world: &mut World) -> skein_forge_setup::host::Event {
    world.play(Plan::Reconcile { forge: FORGE, adopted: Box::new([]) })
}

/// App 1 kept, installed on `ai` as installation 1 and 2, both accepted.
fn world() -> World {
    let mut world = World::new();
    world.app(b"kit-app");
    world.keep(1);
    for _ in 0_u8..2 {
        fake::install(&mut world.domain, 1, 1, Reach::All).expect("installed");
    }
    world.set(Item::Accepted, item::accepted_item(&[1, 2]).expose());
    world
}

#[test]
fn reconcile_of_a_whole_app_lacks_nothing_and_writes_nothing() {
    let mut world = world();
    let owner = AppOwner { id: 1, login: b"ai".as_slice().into(), kind: Account::Organization };
    assert_eq!(done(reconcile(&mut world)), Outcome::Lacking { lacking: Box::new([]), owner: Some(owner) });
    assert_eq!(world.reads().as_ref(), [Item::AppId, Item::AppKey, Item::Accepted].as_slice());
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn reconcile_names_what_the_app_lost() {
    let mut world = world();
    let mut permissions = List::uncapped();
    for (name, _wanted) in setup::PERMISSIONS {
        let access = if name == b"contents" { Access::Read } else { Access::Write };
        permissions.push((name.into(), access)).expect("room");
    }
    let mut events = List::uncapped();
    for name in setup::EVENTS {
        if name != b"push" {
            events.push(name.into()).expect("room");
        }
    }
    fake::set_app_grants(&mut world.domain, 1, permissions.into_boxed(), events.into_boxed()).expect("grants");
    let Outcome::Lacking { lacking, .. } = done(reconcile(&mut world)) else { panic!("lacking") };
    let expected = [
        Lacking::Permission { name: b"contents".as_slice().into(), access: setup::Access::Write },
        Lacking::Event { name: b"push".as_slice().into() },
    ];
    assert_eq!(lacking.as_ref(), expected.as_slice());
}

#[test]
fn reconcile_prunes_installations_that_are_gone_and_never_uninstalls() {
    let mut world = world();
    fake::uninstall(&mut world.domain, 1).expect("gone");
    done(reconcile(&mut world));
    assert_eq!(world.writes().as_ref(), [Item::Accepted].as_slice());
    assert_eq!(world.get(Item::Accepted), Some(item::accepted_item(&[2]).expose()));
    // An installation nobody accepted stays installed, even where strays may be uninstalled.
    let mut given = super::world::given(FORGE);
    given.uninstall_strays = true;
    let mut world = World::with(given);
    world.app(b"kit-app");
    world.keep(1);
    fake::install(&mut world.domain, 1, 1, Reach::All).expect("installed");
    world.set(Item::Accepted, item::accepted_item(&[]).expose());
    done(reconcile(&mut world));
    assert_eq!(world.domain.installations(1).as_ref(), [1].as_slice());
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn reconcile_repairs_the_hook_if_asked() {
    let mut world = world();
    fake::set_hook(&mut world.domain, 1, None).expect("hook");
    done(reconcile(&mut world));
    assert_eq!(world.hook(1).as_deref(), Some(b"https://kit-app.invalid/".as_slice()));

    let mut given = super::world::given(FORGE);
    given.repair_hook = false;
    let mut world = World::with(given);
    world.app(b"kit-app");
    world.keep(1);
    fake::set_hook(&mut world.domain, 1, None).expect("hook");
    done(reconcile(&mut world));
    assert_eq!(world.hook(1), None);
}

#[test]
fn reconcile_refuses_a_missing_app_and_a_revoked_key() {
    let mut world = world();
    world.keep(9);
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::App, b"9", Why::Refused(401)));
    world.keep(1);
    fake::revoke_key(&mut world.domain, 1).expect("an App");
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::App, b"1", Why::Refused(401)));
    world.forget(Item::AppId);
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::App, b"id", Why::Missing));
}
