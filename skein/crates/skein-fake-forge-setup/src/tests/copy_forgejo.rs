//! A Forgejo admin's Copy of a public repository: the domain's own repository the address names,
//! copied by migration with its commits and files, the given files on top and the bot's write.
use super::world::{FORGE, World, done, fail, forgejo_given, stopped};
use skein_fake_forge_domain::{self as fake, Signature, api::Permission};
use skein_forge_setup::{
    host::{Event, File, Plan},
    item::Item,
    plan::{Outcome, Stage, Why},
};
use skein_lib::List;

const ANN: u64 = 2;
const APP: &[u8] = b"acme/app";
const SOURCE: &[u8] = b"pub/lib";
const FROM: &[u8] = b"https://source.invalid/pub/lib";
const LIB: &[u8] = b"src/lib.rs";
const LIB_TEXT: &[u8] = b"pub fn lib() {}\n";
const KIT: &[u8] = b"kit.toml";
const KIT_TEXT: &[u8] = b"[kit]\nrepository = \"acme/app\"\n";

/// An admin `root` (1) and a plain user `ann` (2), who owns the orgs; the bot `kit` exists, as
/// Reconcile made it.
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

/// The public repository `pub/lib`: its first commit and one with `src/lib.rs` on main.
fn source(world: &mut World) {
    fake::create_repository(&mut world.domain, &world.config, 10, SOURCE, b"lib", ANN).expect("a source");
    let env = world.env.with(world.config.clone());
    let author = Signature { name: b"ann".as_slice().into(), email: b"ann@example.invalid".as_slice().into() };
    fake::create_file(&mut world.domain, &env, SOURCE, b"main", LIB, LIB_TEXT, b"Add lib", author, ANN)
        .expect("a source file");
}

fn file(path: &[u8], content: &[u8]) -> File {
    File { path: path.into(), content: content.into() }
}

fn copy_from(world: &mut World, from: &[u8], files: Box<[File]>) -> Event {
    let (org, repository) = (b"acme".as_slice().into(), b"app".as_slice().into());
    world.play(Plan::Copy { forge: FORGE, org, repository, from: from.into(), files })
}

fn copy(world: &mut World) -> Event {
    copy_from(world, FROM, Box::new([file(KIT, KIT_TEXT)]))
}

/// The id a Copy ended with, on the source's main.
fn copied(event: Event) -> u64 {
    let Outcome::Copied { id, branch } = done(event) else { panic!("expected Copied") };
    assert_eq!(branch.as_ref(), b"main");
    id.get()
}

fn tip(world: &World, full: &[u8]) -> u64 {
    world.domain.branch(full, b"main").expect("a main")
}

fn content(world: &World, full: &[u8], path: &[u8]) -> Option<Box<[u8]>> {
    world.domain.object(tip(world, full)).expect("main's commit").tree.get(path).cloned()
}

/// The commits of main, newest first.
fn chain(world: &World, full: &[u8]) -> Box<[u64]> {
    let mut chain = List::uncapped();
    let mut at = Some(tip(world, full));
    while let Some(commit) = at {
        chain.push(commit).expect("room");
        at = world.domain.object(commit).expect("a commit").parent;
    }
    chain.into_boxed()
}

/// How many times the run wrote the mark; Reconcile's own writes are not it.
fn marks(world: &World) -> usize {
    let mut count = 0_usize;
    for item in &world.writes() {
        if *item == Item::Copying {
            count = count.saturating_add(1);
        }
    }
    count
}

fn bot(world: &World) -> u64 {
    world.domain.user_named(b"kit").expect("the bot exists").id
}

#[test]
fn the_copy_holds_the_sources_commits_the_files_on_top_and_the_bots_write() {
    let mut world = world();
    source(&mut world);
    let before = chain(&world, SOURCE);
    assert_eq!(before.len(), 2);
    let id = copied(copy(&mut world));
    assert_eq!(world.domain.repository_id(APP), Some(u32::try_from(id).expect("a small id")));
    assert_ne!(world.domain.repository_id(SOURCE), Some(u32::try_from(id).expect("a small id")));
    let made = chain(&world, APP);
    assert_eq!(made.len(), 3, "the source's two commits and the file's");
    assert_eq!(made.get(1..), Some(&*before), "the source's commits underneath");
    assert_eq!(content(&world, APP, LIB).as_deref(), Some(LIB_TEXT));
    assert!(content(&world, APP, b"README.md").is_some());
    assert_eq!(content(&world, APP, KIT).as_deref(), Some(KIT_TEXT));
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
    assert_eq!(world.domain.permission(APP, ANN), Ok(Permission::Admin), "the org's owner keeps its own");
    assert_eq!(chain(&world, SOURCE), before, "the source is as it was");
    assert_eq!(marks(&world), 1, "the mark, once");
}

#[test]
fn a_second_run_is_done_with_the_same_id_and_nothing_duplicated() {
    let mut world = world();
    source(&mut world);
    let id = copied(copy(&mut world));
    let before = chain(&world, APP);
    assert_eq!(copied(copy(&mut world)), id);
    assert_eq!(chain(&world, APP), before);
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
    assert_eq!(marks(&world), 1, "no second Migrate");
}

#[test]
fn a_copy_cut_after_migrate_is_deleted_and_made_again() {
    let mut world = world();
    source(&mut world);
    fake::users::org(&mut world.domain, b"acme", ANN).expect("an org");
    fake::create_empty_repository(&mut world.domain, &world.config, APP, ANN).expect("a cut copy");
    let cut = world.domain.repository_id(APP).expect("the cut copy");
    world.set(Item::Copying, &[1]);
    let id = copied(copy(&mut world));
    assert_ne!(id, u64::from(cut), "a new repository, the cut one deleted");
    assert_eq!(chain(&world, APP).len(), 3);
    assert_eq!(content(&world, APP, LIB).as_deref(), Some(LIB_TEXT));
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
    assert_eq!(marks(&world), 1, "the mark again, after the delete");
}

#[test]
fn deleting_the_cut_copy_takes_its_hooks_and_grants_with_it() {
    let mut world = world();
    source(&mut world);
    fake::users::org(&mut world.domain, b"acme", ANN).expect("an org");
    fake::create_empty_repository(&mut world.domain, &world.config, APP, ANN).expect("a cut copy");
    let cut = world.domain.repository_id(APP).expect("the cut copy");
    fake::users::repository_hook(&mut world.domain, cut, b"https://hook.invalid/", b"s", &[], true).expect("a hook");
    world.set(Item::Copying, &[1]);
    let id = copied(copy(&mut world));
    assert_eq!(world.domain.repository_hooks(cut).len(), 0, "the cut copy's hook is gone");
    assert_eq!(world.domain.repository_hooks(u32::try_from(id).expect("a small id")).len(), 0);
    assert_eq!(world.domain.permission(APP, bot(&world)), Ok(Permission::Write));
}

#[test]
fn a_copy_cut_by_its_source_is_made_again_once_the_source_is_there() {
    let mut world = world();
    let stop = stopped(copy(&mut world));
    assert_eq!(stop, fail(Stage::Repository, APP, Why::Refused(422)), "an unreachable source");
    let left = world.domain.repository_id(APP).expect("an empty repository is left");
    assert_eq!(world.domain.branch(APP, b"main"), None);
    assert_eq!(world.get(Item::Copying), Some([1].as_slice()), "the mark names it as this copy's");
    source(&mut world);
    let id = copied(copy(&mut world));
    assert_ne!(id, u64::from(left));
    assert_eq!(content(&world, APP, LIB).as_deref(), Some(LIB_TEXT));
}

#[test]
fn a_name_taken_by_another_is_left_alone() {
    let mut world = world();
    source(&mut world);
    fake::users::org(&mut world.domain, b"acme", ANN).expect("an org");
    fake::create_repository(&mut world.domain, &world.config, 11, APP, b"app", ANN).expect("another's");
    let before = chain(&world, APP);
    assert_eq!(stopped(copy(&mut world)), fail(Stage::Repository, APP, Why::Taken));
    assert_eq!(chain(&world, APP), before);
    assert_eq!(world.domain.repository_id(APP), Some(11));
    assert_eq!(marks(&world), 0, "no mark");
}

#[test]
fn a_plain_users_token_is_no_admin_and_nothing_is_made() {
    let mut world = world();
    source(&mut world);
    world.set(Item::AdminToken, b"ann-api");
    assert_eq!(stopped(copy(&mut world)), fail(Stage::Admin, b"kit-admin", Why::NotAdmin));
    assert!(world.domain.org(b"acme").is_none());
    assert_eq!(world.domain.repository_id(APP), None);
}
