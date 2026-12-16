//! A run's repositories copied from their remotes' bases (temper/docs/design/domain/worker/checkouts-prepare.md,
//! 1.1 and 2; temper/docs/design/domain/worker/bases.md, 4.1).

use temper_fake_checkout::{
    git::{Remote, Tree},
    in_git,
};
use temper_worker_checkout_world::{
    LIMITS, Settings, World,
    client::{Pick, Plan},
    translate,
};
use temper_worker_domain_checkout::bases::Copies;
use temper_worker_domain_checkout::git::{Commit, Kind, Op, Place};
use temper_worker_domain_checkout::{Event, Limits, Prepared};

use super::bases::{ITERATIONS, place, ready};

/// A world of `repositories` remotes, a hold of up to `hold` of them.
fn world(workspaces: u32, repositories: u32, hold: u32) -> World {
    World::new(Settings {
        checkout: Limits { workspaces, preparations: 2, repositories: hold, conflicts: 1, path_bytes: 64, ..LIMITS },
        repositories,
        ..Settings::calm(1)
    })
}

fn plan() -> Plan {
    Plan { bases: true, pushes: 0, start: Some(Pick::Branch), ..Plan::simple(0) }
}

/// Warm the remote at `at` with a hook, leaving `target/compiled` among what the hook wrote.
fn warm(world: &mut World, at: usize) -> Commit {
    world.edit_main(at, b".gitignore", b"target/\n");
    let tip = world.add_warm_hook(at);
    let update = ready(world, at, tip, None);
    let staged = [world.base_path(at, true).as_slice(), b"/tree/target/compiled"].concat();
    world.write_disk(&staged, b"the hook's output");
    place(world, update, tip);
    tip
}

fn prepare(world: &mut World, plan: Plan) -> u64 {
    let client = world.submit(world.now(), plan);
    world.run(ITERATIONS);
    assert!(matches!(world.client(client).prepared, Some(Prepared::Ready { .. })), "ready: {:?}", world.trace());
    client
}

fn kinds(world: &World, client: u64) -> Vec<Kind> {
    world.client(client).asked.iter().map(Op::kind).collect()
}

/// The `by` and `head` of each copy the client asked.
fn copies(world: &World, client: u64) -> Vec<(Copies, Commit)> {
    world
        .client(client)
        .asked
        .iter()
        .filter_map(|op| match op {
            Op::CopyBase { by, head, .. } => Some((*by, *head)),
            _ => None,
        })
        .collect()
}

/// `(clean, keep_ignored, copied_index)` of each check out the client asked.
fn check_outs(world: &World, client: u64) -> Vec<(bool, bool, bool)> {
    world
        .client(client)
        .asked
        .iter()
        .filter_map(|op| match op {
            Op::CheckOut { clean, keep_ignored, copied_index, .. } => Some((*clean, *keep_ignored, *copied_index)),
            _ => None,
        })
        .collect()
}

fn repository(world: &World, client: u64, name: &[u8]) -> Tree {
    let workspace = world.client(client).workspace.expect("a ready workspace");
    let at = Place { workspace, repository: name.into(), git: None };
    world.disk_tree(&translate::path(&at))
}

fn files(mut tree: Tree) -> Tree {
    tree.retain(|path, _| !in_git(path));
    tree
}

#[test]
fn a_hold_with_a_base_copies_it_by_the_probes_answer_and_cleans_to_its_start() {
    for (supported, by) in [(true, Copies::Clone), (false, Copies::Bytes)] {
        let mut world = world(1, 1, 1);
        let base = warm(&mut world, 0);
        let scratch = [world.base_path(0, false).as_slice(), b"/tree/scratch"].concat();
        world.write_disk(&scratch, b"untracked in the base");
        let start = world.edit_main(0, b"README", b"newer than the base");
        world.restart_with_clone_support(supported);
        let client = prepare(&mut world, plan());

        let asked = kinds(&world, client);
        let position = |kind| asked.iter().position(|asked| *asked == kind).expect("asked");
        assert!(!asked.contains(&Kind::Clone), "a copy takes the clone's place: {asked:?}");
        assert!(position(Kind::Make) < position(Kind::CopyBase), "the workspace is made first: {asked:?}");
        assert!(position(Kind::CopyBase) < position(Kind::Fetch), "its fetches follow the copy: {asked:?}");
        assert!(position(Kind::Fetch) < position(Kind::CheckOut), "and then the check out: {asked:?}");
        assert_eq!(copies(&world, client), [(by, base)]);
        assert_eq!(check_outs(&world, client), [(true, true, true)]);

        let mut tree = world.forge().tree(translate::fake(start));
        tree.insert(b"target/compiled".to_vec(), b"the hook's output".to_vec());
        assert_eq!(files(repository(&world, client, b"r0")), tree, "the start's tree, the hook's outputs kept");
    }
}

#[test]
fn a_hold_of_two_repositories_copies_the_one_with_a_base_and_clones_the_other() {
    let mut world = world(1, 2, 2);
    world.set_repositories(0, &[0, 1]);
    let base = warm(&mut world, 0);
    let client = prepare(&mut world, plan());
    let asked = &world.client(client).asked;
    let made: Vec<_> = asked
        .iter()
        .filter_map(|op| match op {
            Op::CopyBase { at, .. } => Some((Kind::CopyBase, at.repository.to_vec())),
            Op::Clone { at, .. } => Some((Kind::Clone, at.repository.to_vec())),
            _ => None,
        })
        .collect();
    assert_eq!(made, [(Kind::CopyBase, b"r0".to_vec()), (Kind::Clone, b"r1".to_vec())]);
    assert_eq!(copies(&world, client)[0].1, base);
    assert_eq!(
        check_outs(&world, client),
        [(true, true, true), (true, false, false)],
        "each repository as it was made"
    );
}

#[test]
fn a_copied_repository_pins_the_landing_branch_as_fetched_in_its_hold() {
    let mut world = world(1, 1, 1);
    let base = warm(&mut world, 0);
    let tip = world.edit_main(0, b"README", b"main moved after the warm");
    assert_ne!(tip, base);
    world.restart_with_clone_support(true);
    let client = prepare(&mut world, Plan { landing: true, start: Some(Pick::Base), ..plan() });
    assert_eq!(copies(&world, client), [(Copies::Clone, base)]);
    let repository = repository(&world, client, b"r0");
    assert_eq!(
        repository.get(b".git/refs/temper/landing".as_slice()).map(Vec::as_slice),
        Some(translate::fake(tip).to_le_bytes().as_slice()),
        "the landing branch's tip as this hold fetched it: not the base's head, and present"
    );
    assert!(
        !repository
            .keys()
            .any(|path| path.starts_with(b".git/refs/heads/") || path.starts_with(b".git/refs/temper/bases")),
        "no reference of the base reaches the copy"
    );
}

#[test]
fn a_repository_without_a_base_is_cloned_and_checked_out_unreduced() {
    let mut world = world(1, 1, 1);
    let client = prepare(&mut world, plan());
    assert!(kinds(&world, client).contains(&Kind::Clone));
    assert!(!kinds(&world, client).contains(&Kind::CopyBase));
    assert_eq!(check_outs(&world, client), [(true, false, false)]);
}

#[test]
fn a_spec_that_does_not_allow_bases_clones_a_repository_that_has_one() {
    let mut world = world(1, 1, 1);
    warm(&mut world, 0);
    world.restart_with_clone_support(true);
    let client = prepare(&mut world, Plan { bases: false, ..plan() });
    assert!(kinds(&world, client).contains(&Kind::Clone));
    assert!(!kinds(&world, client).contains(&Kind::CopyBase));
    assert_eq!(check_outs(&world, client), [(true, false, false)]);
}

#[test]
fn a_remote_whose_first_warm_is_not_yet_placed_is_cloned() {
    let mut world = world(2, 1, 1);
    let tip = world.add_warm_hook(0);
    let update = ready(&mut world, 0, tip, None);
    let client = world.submit(world.now(), plan());
    world.run_until(ITERATIONS, |world| world.client(client).prepared.is_some());
    assert!(matches!(world.client(client).prepared, Some(Prepared::Ready { .. })));
    assert!(kinds(&world, client).contains(&Kind::Clone));
    assert!(!kinds(&world, client).contains(&Kind::CopyBase));
    place(&mut world, update, tip);
    world.run(ITERATIONS);
}

#[test]
fn a_failed_copy_is_followed_by_a_clone_and_an_unreduced_check_out_in_the_same_hold() {
    let mut world = world(1, 1, 1);
    warm(&mut world, 0);
    world.restart_with_clone_support(true);
    let index = [world.base_path(0, false).as_slice(), b"/git/index"].concat();
    world.write_disk(&index, b"damaged");
    let client = prepare(&mut world, plan());
    let asked = kinds(&world, client);
    let position = |kind| asked.iter().position(|asked| *asked == kind).expect("asked");
    assert!(position(Kind::Make) < position(Kind::CopyBase) && position(Kind::CopyBase) < position(Kind::Clone));
    assert_eq!(check_outs(&world, client), [(true, false, false)], "unreduced, as with no base");
    let [(told, detail)] = world.copy_failures() else { panic!("one line for the one copy") };
    assert_eq!(*told, client);
    let detail = String::from_utf8_lossy(detail);
    assert!(
        detail.starts_with("copy: Broken (workspace 0, repository 0 r0, command cp, operation "),
        "the stage `copy` in a prepare detail's form: {detail}"
    );
    assert!(!files(repository(&world, client, b"r0")).contains_key(b"target/compiled".as_slice()));
}

#[test]
fn an_aborted_copy_is_neither_cloned_nor_told() {
    let mut world = world(1, 1, 1);
    warm(&mut world, 0);
    world.restart_with_clone_support(true);
    let client = world.submit(world.now(), plan());
    world.run_until(ITERATIONS, |world| world.in_flight(client) == Some(Kind::CopyBase));
    let hold = world.client(client).hold.expect("held");
    world.send(Event::Abort { hold });
    world.run(ITERATIONS);
    assert_eq!(world.client(client).prepared, Some(Prepared::Aborted));
    assert!(!kinds(&world, client).contains(&Kind::Clone), "an abort ends the prepare, it does not fall back");
    assert_eq!(world.copy_failures(), []);
}

#[test]
fn a_kept_workspace_is_taken_up_with_no_make_clone_copy_or_check_out() {
    for with_base in [false, true] {
        let mut world = world(1, 1, 1);
        if with_base {
            warm(&mut world, 0);
        }
        world.restart_with_clone_support(true);
        let saver = world.submit(world.now(), Plan { save: true, keep: true, ..plan() });
        world.run(ITERATIONS);
        assert!(matches!(world.client(saver).prepared, Some(Prepared::Ready { .. })));
        assert_eq!(world.kept().len(), 1, "a mark to take up");
        world.restart_with_clone_support(true);
        let resumer = world.submit(world.now(), Plan { start: Some(Pick::Saved), ..plan() });
        world.run(ITERATIONS);
        assert!(matches!(world.client(resumer).prepared, Some(Prepared::Ready { .. })));
        let asked = kinds(&world, resumer);
        for kind in [Kind::Make, Kind::Clone, Kind::CopyBase, Kind::CheckOut] {
            assert!(!asked.contains(&kind), "base {with_base}: {kind:?} asked in {asked:?}");
        }
        assert!(world.kept().is_empty(), "the mark is consumed");
    }
}

#[test]
fn a_workstreams_later_run_copies_its_repository_again_where_it_would_reset_it() {
    let mut world = world(1, 1, 1);
    let first = prepare(&mut world, plan());
    assert!(kinds(&world, first).contains(&Kind::Clone));
    let workspace = world.client(first).workspace.expect("ready");
    let at = Place { workspace, repository: b"r0".as_slice().into(), git: None };
    let repository_path = translate::path(&at);
    world.write_disk(&[repository_path.as_slice(), b"/leftover"].concat(), b"the first run's");
    world.write_disk(&[repository_path.as_slice(), b"/target/old-build"].concat(), b"the first run's output");
    let base = warm(&mut world, 0);
    let second = prepare(&mut world, plan());
    assert_eq!(world.client(second).workspace, Some(workspace), "the workstream's own workspace");
    let asked = kinds(&world, second);
    assert!(
        !asked.contains(&Kind::Make) && !asked.contains(&Kind::Clone),
        "the cached repository is not reused: {asked:?}"
    );
    assert_eq!(copies(&world, second), [(Copies::Bytes, base)]);
    assert_eq!(check_outs(&world, second), [(true, true, true)]);
    let tree = files(repository(&world, second, b"r0"));
    assert!(!tree.contains_key(b"leftover".as_slice()) && !tree.contains_key(b"target/old-build".as_slice()));
    assert!(tree.contains_key(b"target/compiled".as_slice()), "the base's own outputs");
}

#[test]
fn a_copys_pack_count_starts_at_its_bases_so_a_base_at_twenty_four_is_due_at_its_first_check_out() {
    // Each update counts its check out and its contents: eleven leave 22, twelve 24.
    for (updates, due) in [(11_u32, false), (12, true)] {
        let mut world = world(1, 1, 1);
        let tip = world.add_warm_hook(0);
        for index in 1..=updates {
            let update = ready(&mut world, 0, tip, (index != 1).then_some(tip));
            place(&mut world, update, tip);
        }
        let client = prepare(&mut world, plan());
        assert_eq!(copies(&world, client).len(), 1);
        let packs: Vec<_> = world.client(client).asked.iter().filter(|op| op.kind() == Kind::Pack).collect();
        assert_eq!(packs.len(), usize::from(due), "after {updates} updates: {packs:?}");
        if let [Op::Pack { store, .. }] = packs.as_slice() {
            assert_eq!(*store, None, "the repository's count alone");
        }
    }
}
