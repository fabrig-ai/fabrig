//! Check: a Forgejo's two tokens must belong to one user who is no administrator.
use super::world::{FORGE, World, done, fail, stopped};
use skein_fake_forge_domain as fake;
use skein_forge_setup::{
    host::{Event, Plan},
    item::Item,
    plan::{Outcome, Stage, Why},
};

fn check(world: &mut World) -> Event {
    world.play(Plan::Check { forge: FORGE })
}

/// Ann's two tokens kept, and nothing else.
fn world() -> World {
    let mut world = World::forgejo();
    world.set(Item::ApiToken, b"ann-api");
    world.set(Item::GitToken, b"ann-git");
    world
}

fn identity(id: u64, login: &[u8]) -> Outcome {
    Outcome::Identity { id, login: login.into() }
}

#[test]
fn check_writes_the_user_when_none_is_kept() {
    let mut world = world();
    assert_eq!(done(check(&mut world)), identity(1, b"ann"));
    assert_eq!(world.reads().as_ref(), [Item::ApiToken, Item::GitToken, Item::User].as_slice());
    assert_eq!(world.writes().as_ref(), [Item::User].as_slice());
    assert_eq!(world.get(Item::User), Some(1_u64.to_le_bytes().as_slice()));
}

#[test]
fn check_writes_nothing_when_the_kept_user_matches() {
    let mut world = world();
    world.set(Item::User, &1_u64.to_le_bytes());
    assert_eq!(done(check(&mut world)), identity(1, b"ann"));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn check_stops_at_an_administrators_api_token() {
    let mut world = world();
    world.set(Item::ApiToken, b"root-api");
    assert_eq!(stopped(check(&mut world)), fail(Stage::Token, b"api", Why::BotIsAdmin));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn check_stops_at_a_git_token_of_another_user() {
    let mut world = world();
    world.set(Item::GitToken, b"bob-git");
    assert_eq!(stopped(check(&mut world)), fail(Stage::Token, b"git", Why::OtherUser));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn check_stops_at_a_revoked_token() {
    let mut world = world();
    fake::users::revoke(&mut world.domain, b"ann-api").expect("revoked");
    assert_eq!(stopped(check(&mut world)), fail(Stage::Token, b"api", Why::Refused(401)));
    world.set(Item::ApiToken, b"unknown");
    assert_eq!(stopped(check(&mut world)), fail(Stage::Token, b"api", Why::Refused(401)));
}

#[test]
fn check_stops_at_a_kept_user_of_someone_else() {
    let mut world = world();
    world.set(Item::User, &3_u64.to_le_bytes());
    assert_eq!(stopped(check(&mut world)), fail(Stage::Token, b"api", Why::OtherUser));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn check_is_unexpected_on_a_github_forge() {
    let mut world = World::new();
    assert_eq!(stopped(check(&mut world)), fail(Stage::App, b"check", Why::Unexpected));
}

#[test]
fn a_forgejo_forge_plays_no_other_plan_yet() {
    let mut world = world();
    let failure = stopped(world.play(Plan::Reconcile { forge: FORGE, adopted: Box::new([]) }));
    assert_eq!(failure, fail(Stage::Admin, b"kit-admin", Why::Unexpected));
}
