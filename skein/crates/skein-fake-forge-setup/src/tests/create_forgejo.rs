//! A Forgejo admin's Create of a first repository: the org if it is absent, the repository, the
//! bot's write on it and the owner's files on main, all in the domain's own repositories.
use super::world::{FORGE, World, done, fail, forgejo_given, stopped};
use skein_fake_forge_domain::{self as fake, api::Permission};
use skein_forge_setup::{
    host::{Event, File, Plan},
    item::Item,
    plan::{Outcome, Stage, Why},
};

const ROOT: u64 = 1;
const ANN: u64 = 2;
const APP: &[u8] = b"acme/app";
const GUIDE: &[u8] = b"docs/guide.md";
const KIT: &[u8] = b"kit.toml";
const KIT_TEXT: &[u8] = b"[kit]\nrepository = \"acme/app\"\n";
const GUIDE_TEXT: &[u8] = b"# Guide\n";

/// An admin `root` (1) and a plain user `ann` (2), who owns the orgs the run makes; the bot `kit`
/// exists, as Reconcile made it.
fn world() -> World {
    let mut given = forgejo_given(FORGE);
    given.org_owner = Some(b"ann".as_slice().into());
    given.limits.files = 2;
    let mut world = World::forgejo_as(given, &[(b"root", true), (b"ann", false)]);
    world.set(Item::AdminToken, b"root-api");
    let reconcile = Plan::Reconcile { forge: FORGE, adopted: Box::new([]) };
    assert_eq!(done(world.play(reconcile)), Outcome::Nothing);
    world
}

fn file(path: &[u8], content: &[u8]) -> File {
    File { path: path.into(), content: content.into() }
}

fn create(world: &mut World, org: &[u8], files: Box<[File]>) -> Event {
    world.play(Plan::Create { forge: FORGE, org: org.into(), repository: b"app".as_slice().into(), files })
}

fn both() -> Box<[File]> {
    Box::new([file(KIT, KIT_TEXT), file(GUIDE, GUIDE_TEXT)])
}

/// The id a Create ended with, on main.
fn created(event: Event) -> u64 {
    let Outcome::Created { id, branch } = done(event) else { panic!("expected Created") };
    assert_eq!(branch.as_ref(), b"main");
    id.get()
}

fn tip(world: &World, full: &[u8]) -> u64 {
    world.domain.branch(full, b"main").expect("a main")
}

/// What main holds at `path`.
fn content(world: &World, full: &[u8], path: &[u8]) -> Option<Box<[u8]>> {
    let object = world.domain.object(tip(world, full)).expect("main's commit");
    object.tree.get(path).cloned()
}

/// How many commits main has.
fn commits(world: &World, full: &[u8]) -> u32 {
    let mut count = 0_u32;
    let mut at = Some(tip(world, full));
    while let Some(commit) = at {
        count = count.saturating_add(1);
        at = world.domain.object(commit).expect("a commit").parent;
    }
    count
}

fn bot(world: &World) -> u64 {
    world.domain.user_named(b"kit").expect("the bot exists").id
}

#[test]
fn a_fresh_forge_gets_the_org_the_repository_the_bots_write_and_the_files() {
    let mut world = world();
    let id = created(create(&mut world, b"acme", both()));
    assert_eq!(world.domain.org(b"acme").expect("an org").owner, ANN, "owned as given");
    assert_eq!(world.domain.repository_id(APP), Some(u32::try_from(id).expect("a small id")));
    assert_eq!(content(&world, APP, KIT).as_deref(), Some(KIT_TEXT));
    assert_eq!(content(&world, APP, GUIDE).as_deref(), Some(GUIDE_TEXT));
    assert!(content(&world, APP, b"README.md").is_some(), "the first commit stays");
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
    assert_eq!(world.domain.permission(APP, ANN), Ok(Permission::Admin), "the org's owner keeps its own");
    let object = world.domain.object(tip(&world, APP)).expect("main's commit");
    let author = object.author.as_ref().expect("an author");
    assert_eq!((author.name.as_ref(), author.email.as_ref()), (b"kit".as_slice(), b"kit@example.invalid".as_slice()));
}

#[test]
fn a_second_run_is_done_with_the_same_id_and_no_second_commit() {
    let mut world = world();
    let id = created(create(&mut world, b"acme", both()));
    let (before, count) = (tip(&world, APP), commits(&world, APP));
    assert_eq!(count, 3, "the first commit and one per file");
    assert_eq!(created(create(&mut world, b"acme", both())), id);
    assert_eq!((tip(&world, APP), commits(&world, APP)), (before, count));
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
}

#[test]
fn an_existing_org_is_used_as_it_is() {
    let mut world = world();
    fake::users::org(&mut world.domain, b"acme", ROOT).expect("an org");
    created(create(&mut world, b"acme", both()));
    assert_eq!(world.domain.org(b"acme").expect("an org").owner, ROOT, "its owner is not changed");
    assert_eq!(content(&world, APP, KIT).as_deref(), Some(KIT_TEXT));
}

#[test]
fn an_org_name_held_by_a_user_stops_at_the_org() {
    let mut world = world();
    let stop = stopped(create(&mut world, b"ann", both()));
    assert_eq!(stop, fail(Stage::Org, b"ann", Why::Refused(422)));
    assert_eq!(world.domain.repository_id(b"ann/app"), None);
}

#[test]
fn a_repository_with_only_its_first_commit_gets_the_files() {
    let mut world = world();
    fake::users::org(&mut world.domain, b"acme", ANN).expect("an org");
    fake::create_repository(&mut world.domain, &world.config, 10, APP, b"app", ANN).expect("a repository");
    assert_eq!(created(create(&mut world, b"acme", both())), 10);
    assert_eq!(content(&world, APP, KIT).as_deref(), Some(KIT_TEXT));
    assert_eq!(content(&world, APP, GUIDE).as_deref(), Some(GUIDE_TEXT));
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
}

#[test]
fn a_repository_missing_a_file_gets_just_that_file() {
    let mut world = world();
    let id = created(create(&mut world, b"acme", Box::new([file(KIT, KIT_TEXT)])));
    let first = tip(&world, APP);
    assert_eq!(created(create(&mut world, b"acme", both())), id);
    assert_eq!(content(&world, APP, GUIDE).as_deref(), Some(GUIDE_TEXT));
    assert_eq!(content(&world, APP, KIT).as_deref(), Some(KIT_TEXT));
    assert_eq!(world.domain.object(tip(&world, APP)).expect("a commit").parent, Some(first), "one commit more");
}

#[test]
fn a_plain_users_token_is_no_admin_and_nothing_is_made() {
    let mut world = world();
    world.set(Item::AdminToken, b"ann-api");
    assert_eq!(stopped(create(&mut world, b"acme", both())), fail(Stage::Admin, b"kit-admin", Why::NotAdmin));
    assert!(world.domain.org(b"acme").is_none());
    assert_eq!(world.domain.repository_id(APP), None);
}
