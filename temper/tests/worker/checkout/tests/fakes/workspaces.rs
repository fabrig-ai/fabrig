//! Workspace reset, eviction and recovery (temper/docs/design/domain/worker/checkouts.md, 1 and 26;
//! temper/docs/design/protocol/git-operations.md, 1.5).

use skein_lib::{Duration, Time};
use temper_fake_checkout::{
    git::{Remote, Tree},
    in_git,
};
use temper_worker_checkout_world::client::{Pick, Plan};
use temper_worker_checkout_world::{LIMITS, Settings, World, noisy, submit_noisily};
use temper_worker_checkout_world::{hosted, translate};
use temper_worker_domain_checkout::{Landing, Limits, Prepared};
use temper_worker_protocol_git::invocation::Command;

const ITERATIONS: u32 = 100_000;

fn at(secs: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(secs))
}

fn settings(seed: u64) -> Settings {
    Settings {
        checkout: Limits { workspaces: 1, preparations: 1, ..LIMITS },
        repositories: 1,
        workstreams: 2,
        ..Settings::calm(seed)
    }
}

fn plan(workstream: u32) -> Plan {
    Plan { start: Some(Pick::Branch), pushes: 0, ..Plan::simple(workstream) }
}

fn ready(world: &World, client: u64) {
    assert!(matches!(world.client(client).prepared, Some(Prepared::Ready { .. })));
}

fn dirty_files(tracked: &[u8]) -> Tree {
    Tree::from([
        (b"NEW".to_vec(), b"staged new file\n".to_vec()),
        (b".git/temper-index/NEW".to_vec(), b"staged new file\n".to_vec()),
        (tracked.to_vec(), b"unstaged edit\n".to_vec()),
        (b".git/MERGE_HEAD".to_vec(), 1_u64.to_le_bytes().to_vec()),
        (b".git/temper-conflicts/0".to_vec(), tracked.to_vec()),
        (b".gitignore".to_vec(), b"target/\n".to_vec()),
        (b"target/o".to_vec(), b"ignored build output\n".to_vec()),
    ])
}

fn dirty(world: &mut World, at: &[u8]) {
    for (path, content) in world.disk_tree(at).into_iter().filter(|(path, _)| !in_git(path)) {
        world.write_disk(&[at, b"/.git/temper-index/", &path].concat(), &content);
    }
    for (path, content) in dirty_files(b"README") {
        world.write_disk(&[at, b"/", &path].concat(), &content);
    }
}

fn tree_without_merge(mut disk: Tree) -> Tree {
    assert!(!disk.contains_key(b".git/MERGE_HEAD".as_slice()), "no merge in progress");
    assert!(!disk.keys().any(|path| path.starts_with(b".git/temper-conflicts/")), "no conflict state");
    disk.retain(|path, _| !in_git(path));
    disk
}

fn clean_at(world: &World, client: u64, at: &[u8]) {
    ready(world, client);
    assert_eq!(world.checkouts(client), [(b"r0".to_vec(), true)], "the hold requests cleaning");
    let commit = world.forge().branch(world.repository(0), b"main").expect("main exists");
    assert_eq!(tree_without_merge(world.disk_tree(at)), world.forge().tree(commit));
}

#[test]
fn an_evicted_dirty_workspace_starts_at_the_new_workstreams_commit() {
    let mut world = World::new(settings(1));
    let first = world.submit(Time::ZERO, plan(0));
    world.run(ITERATIONS);
    ready(&world, first);
    dirty(&mut world, b"ws/0/r0");
    let before = world.told().0;
    let next = world.submit(world.now(), plan(1));
    world.run(ITERATIONS);
    clean_at(&world, next, b"ws/0/r0");
    assert_eq!(world.client(first).workspace, world.client(next).workspace);
    let (after, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!(after.evicted, before.evicted + 1, "Cached::Evicted");
    assert_eq!((after.makes, after.clones), (before.makes + 1, before.clones + 1));
}

#[test]
fn the_same_workstreams_next_hold_starts_from_exactly_its_commit() {
    let mut world = World::new(settings(1));
    let first = world.submit(Time::ZERO, plan(0));
    world.run(ITERATIONS);
    ready(&world, first);
    dirty(&mut world, b"ws/0/r0");
    let before = world.told().0;
    let next = world.submit(world.now(), plan(0));
    world.run(ITERATIONS);
    clean_at(&world, next, b"ws/0/r0");
    assert_eq!(world.client(first).workspace, world.client(next).workspace);
    let (after, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!(after.reused, before.reused + 1, "Cached::Reused");
    assert_eq!((after.makes, after.clones), (before.makes, before.clones));
}

#[test]
fn a_restart_discards_a_dirty_unmarked_workspace() {
    let mut world = World::new(settings(1));
    let first = world.submit(Time::ZERO, plan(0));
    world.run(ITERATIONS);
    ready(&world, first);
    dirty(&mut world, b"ws/0/r0");
    world.write_disk(b"ws/4294967296/r0/half-written", b"stray");
    world.restart();
    assert!(world.disk_tree(b"ws").is_empty(), "startup removed both unmarked workspaces");
    let before = world.told().0;
    let next = world.submit(world.now(), plan(0));
    world.run(ITERATIONS);
    clean_at(&world, next, b"ws/0/r0");
    assert_eq!(world.client(first).workspace, world.client(next).workspace);
    let (after, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!(after.new, before.new + 1, "Cached::New");
    assert_eq!((after.makes, after.clones), (before.makes + 1, before.clones + 1));
}

#[test]
fn a_saved_start_on_a_dirty_workspace_is_made_again() {
    let mut world = World::new(settings(1));
    let saver = world.submit(Time::ZERO, Plan { save: true, ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, saver);
    let expected = world.client(saver).left[0].clone();
    assert_ne!(world.client(saver).left, world.client(saver).start, "the saved tree has an edit");
    dirty(&mut world, b"ws/0/r0");
    let before = world.told().0;
    let resumer = world.submit(world.now(), Plan { start: Some(Pick::Saved), ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, resumer);
    assert_eq!(world.client(resumer).start.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(tree_without_merge(world.disk_tree(b"ws/0/r0")), expected);
    let (after, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!(after.rebuilt, before.rebuilt + 1, "a saved start rebuilds its cached workspace");
    assert_eq!((after.makes, after.clones), (before.makes + 1, before.clones + 1));
    assert!(world.disk_tree(b"ws/0/r0/.git/temper-index").is_empty(), "the dirty index went with the workspace");
}

#[test]
fn the_two_commands_leave_the_commits_tree_and_nothing_staged() {
    let mut scenario = hosted::scenario();
    let expected = scenario.transport.tree(scenario.base);
    for (path, content) in dirty_files(b"conflict.txt") {
        scenario.checkout.write(&[scenario.at.as_slice(), b"/", &path].concat(), &content);
    }
    let commit = translate::commit(scenario.base);
    for command in [Command::CheckOut { commit }, Command::Clean] {
        let answer = hosted::apply(&mut scenario, &command);
        assert_eq!(answer.exit, 0, "{command:?}: {answer:?}");
    }
    assert_eq!(tree_without_merge(scenario.checkout.tree(&scenario.at)), expected);
    assert_eq!(scenario.checkout.tree(&[scenario.at.as_slice(), b"/.git/temper-index"].concat()), expected);
}

#[test]
fn other_remotes_evict_as_today() {
    let mut world = World::new(Settings { repositories: 2, ..settings(1) });
    world.set_repositories(0, &[0]);
    world.set_repositories(1, &[1]);
    let first = world.submit(Time::ZERO, plan(0));
    let second = world.submit(at(200), plan(1));
    world.run(ITERATIONS);
    ready(&world, first);
    ready(&world, second);
    let (told, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!((told.evicted, told.makes, told.clones), (1, 2, 2));
}

#[test]
fn a_saved_start_evicts_as_today() {
    let mut world = World::new(settings(1));
    let saver = world.submit(Time::ZERO, Plan { save: true, ..plan(0) });
    let other = world.submit(at(200), plan(1));
    world.run(ITERATIONS);
    ready(&world, saver);
    ready(&world, other);
    assert!(matches!(world.client(saver).landings[0].1[0], Landing::Landed { .. }), "the first client saves its edit");
    assert_ne!(world.client(saver).left, world.client(saver).start);
    let before = world.told().0;
    assert_eq!(before.evicted, 1);
    let resumer = world.submit(at(400), Plan { start: Some(Pick::Saved), ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, resumer);
    assert_eq!(world.client(resumer).start, world.client(saver).left, "saved work is restored");
    let (after, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!(after.evicted, before.evicted + 1, "a saved start always makes an empty workspace");
    assert_eq!((after.new, after.evicted, after.makes, after.clones), (1, 2, 3, 3));
}

#[test]
fn a_noisy_run_holds_the_referees() {
    for seed in 0..10 {
        let settings = noisy(seed);
        let mut world = World::new(settings);
        submit_noisily(&mut world, &settings, seed);
        world.run(ITERATIONS);
    }
}

#[test]
fn what_an_earlier_worker_left_is_made_again() {
    let mut world = World::new(Settings { leftovers: 1000, ..settings(1) });
    let client = world.submit(Time::ZERO, plan(0));
    world.run(ITERATIONS);
    ready(&world, client);
    assert_eq!(world.stats().made_over, 1);
    let (told, lost) = world.told();
    assert_eq!(lost, 0);
    assert_eq!((told.new, told.makes, told.clones), (1, 1, 1));
}

#[test]
fn a_noisy_run_across_restarts_holds_the_referees() {
    for seed in 0..10 {
        let settings = noisy(seed);
        let mut world = World::new(settings);
        submit_noisily(&mut world, &settings, seed);
        world.run(ITERATIONS);
        world.restart();
        submit_noisily(&mut world, &settings, seed);
        world.run(ITERATIONS);
    }
}

#[test]
fn a_restart_keeps_the_count_of_facts_dropped_before_it() {
    let mut world =
        World::new(Settings { checkout: Limits { workspaces: 2, preparations: 2, facts: 2, ..LIMITS }, ..settings(1) });
    world.submit(Time::ZERO, plan(0));
    world.submit(Time::ZERO, plan(1));
    world.run(ITERATIONS);
    let before = world.told().1;
    world.restart();
    let after = world.told().1;
    let client = world.submit(world.now(), plan(0));
    world.run(ITERATIONS);
    ready(&world, client);
    assert!(before > 0, "simultaneous holds exceed the two-fact queue");
    assert_eq!(after, before, "the cumulative fact counters retain their lost count");
}

#[test]
fn an_unchanged_save_keeps_its_start_and_a_failed_or_absent_save_keeps_nothing() {
    let mut config = settings(30);
    config.edit = 0;
    let mut world = World::new(config);
    let client = world.submit(Time::ZERO, Plan { save: true, keep: true, ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, client);
    let start = world.forge().branch(world.repository(0), b"main").expect("start");
    assert_eq!(world.kept()[0].repositories[0].commit, translate::commit(start));
    for save in [true, false] {
        let mut config = settings(30);
        config.refusing = 1000;
        let mut world = World::new(config);
        let client = world.submit(Time::ZERO, Plan { save, keep: true, ..plan(0) });
        world.run(ITERATIONS);
        ready(&world, client);
        assert_eq!(world.kept().len(), 0, "failed or absent save");
    }
}

#[test]
fn a_cut_runs_workspace_survives_restart_and_is_taken_up_without_checkout() {
    let mut world = World::new(settings(31));
    let saver = world.submit(Time::ZERO, Plan { save: true, keep: true, ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, saver);
    let marks = world.kept();
    assert_eq!(marks.len(), 1);
    let commit = world.forge().branch(world.repository(0), b"saved/0").expect("saved branch");
    assert_eq!(marks[0].repositories[0].commit, translate::commit(commit));
    world.write_disk(b"ws/0/r0/target/output", b"build output");
    world.write_disk(b"ws/0/r0/.git/smith-check/passed", b"checked");
    world.restart();
    assert_eq!(world.disk_tree(b"ws/0/r0/target").get(b"output".as_slice()), Some(&b"build output".to_vec()));
    let before = world.told().0;
    let resumer = world.submit(world.now(), Plan { start: Some(Pick::Saved), ..plan(0) });
    world.run(ITERATIONS);
    ready(&world, resumer);
    assert!(world.kept().is_empty(), "the mark is consumed");
    assert!(world.checkouts(resumer).is_empty(), "no checkout for a matching saved start");
    assert_eq!(world.told().0.makes, before.makes);
    assert_eq!(world.told().0.clones, before.clones);
    assert_eq!(world.disk_tree(b"ws/0/r0/.git/smith-check").get(b"passed".as_slice()), Some(&b"checked".to_vec()));
    assert_eq!(world.disk_tree(b"ws/0/r0/target").get(b"output".as_slice()), Some(&b"build output".to_vec()));
}

#[test]
fn a_kept_workspace_is_rebuilt_for_another_start_or_saved_commit() {
    for changed_commit in [false, true] {
        let mut world = World::new(settings(32));
        world.submit(Time::ZERO, Plan { save: true, keep: true, ..plan(0) });
        world.run(ITERATIONS);
        world.write_disk(b"ws/0/r0/target/output", b"old build");
        world.restart();
        if changed_commit {
            world.advance_at(world.now(), 0, b"saved/0");
        }
        let before = world.told().0;
        let start = if changed_commit { Pick::Saved } else { Pick::Branch };
        let resumer = world.submit(world.now(), Plan { start: Some(start), ..plan(0) });
        world.run(ITERATIONS);
        ready(&world, resumer);
        assert_eq!(world.kept().len(), 0);
        assert_eq!(world.told().0.makes, before.makes + 1);
        assert_eq!(world.told().0.clones, before.clones + 1);
        assert!(world.disk_tree(b"ws/0/r0/target").is_empty());
    }
}

#[test]
fn another_workstream_evicts_the_oldest_kept_workspace_from_empty() {
    let mut config = settings(34);
    config.checkout.workspaces = 2;
    config.workstreams = 3;
    let mut world = World::new(config);
    let first = world.submit(Time::ZERO, Plan { save: true, keep: true, ..plan(0) });
    world.run(ITERATIONS);
    world.submit(world.now(), Plan { save: true, keep: true, ..plan(1) });
    world.run(ITERATIONS);
    world.write_disk(b"ws/0/r0/target/output", b"old build");
    world.restart();
    let before = world.told().0;
    let next = world.submit(world.now(), plan(2));
    world.run(ITERATIONS);
    ready(&world, next);
    assert_eq!(world.client(first).workspace, world.client(next).workspace);
    assert_eq!(world.told().0.makes, before.makes + 1);
    assert!(world.disk_tree(b"ws/0/r0/target").is_empty());
    assert_eq!(world.kept().len(), 1, "the newer mark remains");
}
