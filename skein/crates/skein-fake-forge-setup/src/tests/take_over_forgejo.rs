//! A Forgejo owner's handed admin token: checked as an admin's, written as `AdminToken`, and every
//! other token of the admin deleted.
use super::world::{FORGE, World, done, fail, stopped};
use skein_fake_forge_domain as fake;
use skein_forge_setup::{
    host::Plan,
    item::Item,
    plan::{Outcome, Stage, Why},
};
use skein_lib::{List, Secret};

const ROOT: u64 = 1;
const ANN: u64 = 2;

/// An admin `root` (1) with the tokens `api` and `git` of the world, and two more of its own,
/// `old` and `older`; a plain user `ann` (2). The owner holds no admin token yet.
fn world() -> World {
    let mut world = World::forgejo_as(super::world::forgejo_given(FORGE), &[(b"root", true), (b"ann", false)]);
    for (name, secret) in [(b"old".as_slice(), b"root-old".as_slice()), (b"older", b"root-older")] {
        fake::users::token(&mut world.domain, ROOT, name, secret).expect("a token");
    }
    world
}

fn take_over(world: &mut World, token: &[u8]) -> skein_forge_setup::host::Event {
    world.play(Plan::TakeOver { forge: FORGE, admin_token: Secret::new(token.into()) })
}

/// The names of the user's tokens.
fn names(world: &World, user: u64) -> Box<[Box<[u8]>]> {
    let mut names = List::uncapped();
    for (_, name) in &world.domain.tokens_of(user) {
        names.push(name.clone()).expect("room");
    }
    names.into_boxed()
}

#[test]
fn an_admins_token_is_written_and_the_admins_other_tokens_are_gone() {
    for (handed, kept) in
        [(b"root-api".as_slice(), b"api".as_slice()), (b"root-git", b"git"), (b"root-older", b"older")]
    {
        let mut world = world();
        assert_eq!(done(take_over(&mut world, handed)), Outcome::Nothing);
        assert_eq!(world.get(Item::AdminToken), Some(handed), "written as the admin token");
        assert_eq!(names(&world, ROOT).as_ref(), [Box::<[u8]>::from(kept)].as_slice(), "only the handed one stays");
        assert_eq!(world.domain.token_user(handed), Some(ROOT));
        assert_eq!(names(&world, ANN).len(), 2, "another user's tokens are not the admin's");
    }
}

#[test]
fn a_second_run_with_the_kept_token_changes_nothing() {
    let mut world = world();
    assert_eq!(done(take_over(&mut world, b"root-api")), Outcome::Nothing);
    assert_eq!(done(take_over(&mut world, b"root-api")), Outcome::Nothing);
    assert_eq!(names(&world, ROOT).len(), 1);
}

#[test]
fn a_token_that_is_not_an_admins_stops_not_admin_and_nothing_is_written_or_deleted() {
    let mut world = world();
    let stop = stopped(take_over(&mut world, b"ann-api"));
    assert_eq!(stop, fail(Stage::Admin, b"kit-admin", Why::NotAdmin));
    assert_eq!(world.get(Item::AdminToken), None);
    assert_eq!(names(&world, ROOT).len(), 4);
    assert_eq!(names(&world, ANN).len(), 2);
}

#[test]
fn an_unknown_token_is_refused_401() {
    let mut world = world();
    let stop = stopped(take_over(&mut world, b"nobody"));
    assert_eq!(stop, fail(Stage::Admin, b"kit-admin", Why::Refused(401)));
    assert_eq!(world.get(Item::AdminToken), None);
    assert_eq!(names(&world, ROOT).len(), 4);
}
