//! Reachable's pages and Welcome's proof.
use super::world::{FORGE, World, done, fail, stopped};
use skein_fake_forge_domain::{self as fake, apps::Reach};
use skein_forge_setup::{
    host::Plan,
    item::{self, Item},
    plan::{Outcome, Stage, Why},
    reachable::Reached,
};

fn page(world: &mut World, installation: u64, page: u32) -> skein_forge_setup::host::Event {
    world.play(Plan::Reachable {
        forge: FORGE,
        installation: Some(installation),
        page: page.try_into().expect("nonzero"),
    })
}
fn welcome(world: &mut World, installation: u64, account: u64, login: &[u8]) -> skein_forge_setup::host::Event {
    world.play(Plan::WelcomeRepository { forge: FORGE, installation, account, login: login.into() })
}
fn reached(id: u64, name: &[u8]) -> Reached {
    Reached { id, owner_id: 1, owner: b"ai".as_slice().into(), name: name.into(), private: false }
}

/// App 1 kept, installation 1 on `ai` reaching everything of it, accepted.
fn world() -> World {
    let mut world = World::new();
    world.app(b"kit-app");
    world.keep(1);
    fake::install(&mut world.domain, 1, 1, Reach::All).expect("installed");
    world.set(Item::Accepted, item::accepted_item(&[1]).expose());
    world
}

#[test]
fn reachable_pages_hold_what_the_limits_allow() {
    let mut world = world();
    let outcome = done(page(&mut world, 1, 1));
    assert_eq!(outcome, Outcome::Reachable { rows: Box::new([reached(2, b"kit")]), more: true });
    let outcome = done(page(&mut world, 1, 2));
    assert_eq!(outcome, Outcome::Reachable { rows: Box::new([reached(3, b"other")]), more: true });
    let outcome = done(page(&mut world, 1, 3));
    assert_eq!(outcome, Outcome::Reachable { rows: Box::new([]), more: false });
    assert_eq!(world.writes().len(), 0);

    let mut given = super::world::given(FORGE);
    given.limits.reachable = 100;
    let mut world = World::with(given);
    world.app(b"kit-app");
    world.keep(1);
    fake::install(&mut world.domain, 1, 1, Reach::All).expect("installed");
    world.set(Item::Accepted, item::accepted_item(&[1]).expose());
    let outcome = done(page(&mut world, 1, 1));
    assert_eq!(
        outcome,
        Outcome::Reachable { rows: Box::new([reached(2, b"kit"), reached(3, b"other")]), more: false }
    );
}

#[test]
fn reachable_follows_the_installations_reach() {
    let mut world = world();
    fake::set_reach(&mut world.domain, 1, Reach::Listed(Box::new([3]))).expect("reach");
    let outcome = done(page(&mut world, 1, 1));
    assert_eq!(outcome, Outcome::Reachable { rows: Box::new([reached(3, b"other")]), more: true });
}

#[test]
fn reachable_refuses_an_installation_not_accepted_or_not_there() {
    let mut world = world();
    fake::install(&mut world.domain, 1, 2, Reach::All).expect("installed");
    assert_eq!(stopped(page(&mut world, 2, 1)), fail(Stage::Installation, b"2", Why::Missing));
    world.set(Item::Accepted, item::accepted_item(&[1, 7]).expose());
    assert_eq!(stopped(page(&mut world, 7, 1)), fail(Stage::Installation, b"7", Why::Missing));
    world.app(b"other-app");
    fake::install(&mut world.domain, 2, 1, Reach::All).expect("installed");
    world.set(Item::Accepted, item::accepted_item(&[1, 4]).expose());
    assert_eq!(stopped(page(&mut world, 4, 1)), fail(Stage::Installation, b"4", Why::Missing));
}

#[test]
fn a_suspended_installation_is_forbidden_and_a_revoked_key_is_refused() {
    let mut world = world();
    fake::suspend(&mut world.domain, 1, true).expect("suspended");
    assert_eq!(stopped(page(&mut world, 1, 1)), fail(Stage::Installation, b"1", Why::Refused(403)));
    fake::suspend(&mut world.domain, 1, false).expect("lifted");
    fake::revoke_key(&mut world.domain, 1).expect("an App");
    assert_eq!(stopped(page(&mut world, 1, 1)), fail(Stage::Installation, b"1", Why::Refused(401)));
}

#[test]
fn welcome_proves_a_singleton_the_installation_reaches() {
    let mut world = world();
    fake::set_reach(&mut world.domain, 1, Reach::Listed(Box::new([2]))).expect("reach");
    let outcome = done(welcome(&mut world, 1, 1, b"AI"));
    assert_eq!(outcome, Outcome::WelcomeRepository(Some(reached(2, b"kit"))));
    assert_eq!(world.writes().len(), 0);
    // Another account's id or login, whatever the installation reaches, proves nothing.
    assert_eq!(done(welcome(&mut world, 1, 2, b"ai")), Outcome::WelcomeRepository(None));
    assert_eq!(done(welcome(&mut world, 1, 1, b"other")), Outcome::WelcomeRepository(None));
}

#[test]
fn welcome_proves_nothing_unless_exactly_one_repository_is_listed_and_reached() {
    let mut world = world();
    assert_eq!(done(welcome(&mut world, 1, 1, b"ai")), Outcome::WelcomeRepository(None));
    fake::set_reach(&mut world.domain, 1, Reach::Listed(Box::new([2, 3]))).expect("reach");
    assert_eq!(done(welcome(&mut world, 1, 1, b"ai")), Outcome::WelcomeRepository(None));
    // Listed, but not of the account's.
    fake::set_reach(&mut world.domain, 1, Reach::Listed(Box::new([4]))).expect("reach");
    assert_eq!(done(welcome(&mut world, 1, 1, b"ai")), Outcome::WelcomeRepository(None));
    fake::set_reach(&mut world.domain, 1, Reach::Listed(Box::new([2]))).expect("reach");
    fake::suspend(&mut world.domain, 1, true).expect("suspended");
    assert_eq!(done(welcome(&mut world, 1, 1, b"ai")), Outcome::WelcomeRepository(None));
    fake::suspend(&mut world.domain, 1, false).expect("lifted");
    // Welcome names one accepted installation alone.
    world.set(Item::Accepted, item::accepted_item(&[1, 2]).expose());
    assert_eq!(stopped(welcome(&mut world, 1, 1, b"ai")), fail(Stage::Installation, b"1", Why::Missing));
}
