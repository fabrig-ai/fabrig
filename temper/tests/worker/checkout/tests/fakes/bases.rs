//! Focused stories for base updates (temper/docs/design/domain/worker/bases.md, 2–5).

use temper_fake_checkout::git::Tree;
use temper_worker_checkout_world::{LIMITS, Settings, World, client::Plan, translate};
use temper_worker_domain_checkout::bases::{Copies, Operation, Placed, Step, WarmHook, WarmSpec, Warmed};
use temper_worker_domain_checkout::git::{Commit, Op};
use temper_worker_domain_checkout::{Event, Failure, Prepared, Refusal};

pub(super) const ITERATIONS: u32 = 128;

pub(super) fn world(workspaces: u32, repositories: u32) -> World {
    with_permits(workspaces, repositories, 1)
}

pub(super) fn with_permits(workspaces: u32, repositories: u32, preparations: u32) -> World {
    World::new(Settings {
        checkout: temper_worker_domain_checkout::Limits {
            workspaces,
            preparations,
            repositories: 1,
            conflicts: 1,
            path_bytes: 64,
            ..LIMITS
        },
        repositories,
        ..Settings::calm(1)
    })
}

pub(super) fn head(world: &World, place: usize) -> Commit {
    translate::commit(world.forge().branch(world.repository(place), b"main").expect("main"))
}

pub(super) fn spec(world: &World, place: usize, head: Commit) -> WarmSpec {
    WarmSpec {
        remote: world.repository(place).into(),
        git: Some(b"/worker/git".as_slice().into()),
        identity: 3,
        account: Some(7),
        head,
    }
}

pub(super) fn ask(world: &mut World, place: usize, head: Commit) -> u64 {
    world.warm(spec(world, place, head))
}

pub(super) fn wait_warmed(world: &mut World, client: u64) {
    world.run_until(ITERATIONS, |world| world.update(client).warmed.is_some());
}

pub(super) fn ready(world: &mut World, place: usize, head: Commit, from: Option<Commit>) -> u64 {
    let client = ask(world, place, head);
    wait_warmed(world, client);
    assert!(
        matches!(world.update(client).warmed, Some(Warmed::Ready { from: actual, .. }) if actual == from),
        "expected Ready from {from:?}; got {:?}",
        world.update(client).warmed
    );
    client
}

pub(super) fn place(world: &mut World, client: u64, head: Commit) {
    world.place(client, WarmHook::Passed);
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).placed, Some(Placed::Warmed { head: actual, .. }) if actual == head));
}

pub(super) fn warm_first(world: &mut World, place_at: usize) -> Commit {
    let tip = world.add_warm_hook(place_at);
    let client = ready(world, place_at, tip, None);
    place(world, client, tip);
    tip
}

pub(super) fn steps(world: &World, client: u64) -> Vec<Step> {
    world.update(client).io.iter().map(|io| io.step).collect()
}

pub(super) fn cached_heads(world: &World) -> Vec<Commit> {
    world.bases().iter().map(|kept| kept.head).collect()
}

fn file(world: &World, place: usize, warming: bool, path: &[u8]) -> Vec<u8> {
    world.disk_tree(&world.base_path(place, warming)).remove(path).expect("base file")
}

fn write(world: &mut World, place: usize, warming: bool, path: &[u8], bytes: &[u8]) {
    world.write_disk(&[world.base_path(place, warming).as_slice(), b"/", path].concat(), bytes);
}

#[test]
fn first_warm_and_update_keep_only_ignored_outputs_and_private_home() {
    let mut world = world(1, 1);
    world.edit_main(0, b".gitignore", b"target/\n");
    let first = world.add_warm_hook(0);
    let client = ready(&mut world, 0, first, None);
    assert!(world.bases().is_empty(), "the first Ready has not installed a base");
    assert_eq!(steps(&world, client), [Step::Store, Step::Look, Step::Make, Step::CheckOut, Step::Contents]);
    write(&mut world, 0, true, b"tree/target/compiled", b"output");
    write(&mut world, 0, true, b"tree/scratch", b"untracked");
    write(&mut world, 0, true, b"home/state", b"private");
    place(&mut world, client, first);
    assert_eq!(&steps(&world, client)[5..], [Step::Check, Step::Place]);
    let old = world.disk_tree(&world.base_path(0, false));
    let earlier = world.bases()[0].when;
    assert_eq!(&*world.bases()[0].remote, world.repository(0));
    assert_eq!(cached_heads(&world), [first]);

    let second = world.edit_main(0, b"README", b"second");
    let update = ready(&mut world, 0, second, Some(first));
    assert_eq!(steps(&world, update), [Step::Look, Step::Copy, Step::CheckOut, Step::Contents]);
    assert_eq!(world.disk_tree(&world.base_path(0, false)), old, "the hook sees only the staged copy");
    assert_eq!(file(&world, 0, true, b"tree/README"), b"second");
    assert_eq!(file(&world, 0, true, b"tree/target/compiled"), b"output");
    assert_eq!(file(&world, 0, true, b"home/state"), b"private");
    assert!(!world.disk_tree(&world.base_path(0, true)).contains_key(b"tree/scratch".as_slice()));
    place(&mut world, update, second);
    assert_eq!(&steps(&world, update)[4..], [Step::Check, Step::Place]);
    assert_eq!(cached_heads(&world), [second]);
    assert!(world.bases()[0].when > earlier);
    assert_eq!(file(&world, 0, false, b"tree/README"), b"second");
    assert!(world.disk_tree(&world.base_path(0, true)).is_empty());
}

fn warmed_world() -> (World, Commit, Tree) {
    let mut world = world(1, 1);
    let first = warm_first(&mut world, 0);
    let old = world.disk_tree(&world.base_path(0, false));
    (world, first, old)
}

fn assert_old_base(world: &World, first: Commit, old: &Tree) {
    assert_eq!(cached_heads(world), [first]);
    assert_eq!(&world.disk_tree(&world.base_path(0, false)), old);
    assert!(world.disk_tree(&world.base_path(0, true)).is_empty());
}

#[test]
fn a_failed_hook_discards_the_update_and_preserves_the_old_base() {
    let (mut world, first, old) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ready(&mut world, 0, second, Some(first));
    write(&mut world, 0, true, b"tree/README", b"hook edit");
    world.place(client, WarmHook::Failed);
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).placed, Some(Placed::Discarded { .. })));
    assert_eq!(&steps(&world, client)[4..], [Step::Discard]);
    assert_old_base(&world, first, &old);
}

#[test]
fn a_dirty_tree_discards_the_update_and_preserves_the_old_base() {
    let (mut world, first, old) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ready(&mut world, 0, second, Some(first));
    write(&mut world, 0, true, b"tree/README", b"hook edit");
    write(&mut world, 0, true, b"tree/src/lib.rs", b"another edit");
    world.place(client, WarmHook::Passed);
    world.run(ITERATIONS);
    let Some(Placed::Differs { files, cut, .. }) = &world.update(client).placed else {
        panic!("expected a bounded list of changed tracked files");
    };
    assert_eq!(&**files, [Box::<[u8]>::from(b"README".as_slice())]);
    assert!(*cut);
    assert_eq!(&steps(&world, client)[4..], [Step::Check, Step::Discard]);
    assert_old_base(&world, first, &old);
}

pub(super) fn pause_at(world: &mut World, client: u64, step: Step) {
    world.run_until(ITERATIONS, |world| {
        world.update(client).io.last().is_some_and(|io| io.step == step && io.ended.is_none())
    });
}

#[test]
fn cancelling_in_flight_work_discards_only_staging() {
    let (mut world, first, old) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ask(&mut world, 0, second);
    pause_at(&mut world, client, Step::CheckOut);
    assert_eq!(file(&world, 0, true, b"tree/README"), old[b"tree/README".as_slice()]);
    let hold = world.update(client).hold.expect("admitted");
    world.send(Event::Abort { hold });
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).warmed, Some(Warmed::Aborted { .. })));
    assert_eq!(world.update(client).cancels, 1);
    assert_eq!(steps(&world, client), [Step::Look, Step::Copy, Step::CheckOut, Step::Discard]);
    assert_old_base(&world, first, &old);
}

#[test]
fn abort_during_discard_waits_for_staging_to_be_set_aside() {
    let (mut world, first, old) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ready(&mut world, 0, second, Some(first));
    world.place(client, WarmHook::Failed);
    pause_at(&mut world, client, Step::Discard);
    let hold = world.update(client).hold.expect("admitted");
    world.send(Event::Abort { hold });
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).placed, Some(Placed::Aborted { .. })));
    assert_eq!(world.update(client).cancels, 0);
    assert_old_base(&world, first, &old);
}

#[test]
fn a_head_without_the_hook_retires_the_base_without_copying() {
    let mut world = world(1, 1);
    let without = head(&world, 0);
    let first = warm_first(&mut world, 0);
    let client = ask(&mut world, 0, without);
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).warmed, Some(Warmed::NoHook { from: Some(head), .. }) if head == first));
    assert_eq!(steps(&world, client), [Step::Look, Step::Retire]);
    assert!(world.bases().is_empty());
    assert!(world.disk_tree(&world.base_path(0, false)).is_empty());
    assert!(world.disk_tree(&world.base_path(0, true)).is_empty());
    let client = ready(&mut world, 0, first, None);
    assert_eq!(steps(&world, client), [Step::Look, Step::Make, Step::CheckOut, Step::Contents]);
    place(&mut world, client, first);
}

#[test]
fn restart_keeps_only_whole_bases_and_sets_warming_aside() {
    let mut world = world(2, 4);
    let unreadable = warm_first(&mut world, 0);
    let whole = warm_first(&mut world, 1);
    let mismatched = warm_first(&mut world, 2);
    let newer = warm_first(&mut world, 3);
    let before = world.bases();
    write(&mut world, 0, false, b"head", b"incomplete marker\n");
    write(&mut world, 2, false, b"git/HEAD", b"different head\n");
    write(&mut world, 1, true, b"tree/README", b"interrupted update\n");
    world.restart();
    assert_eq!(&*world.bases(), [before[0].clone(), before[2].clone()]);
    assert_eq!(cached_heads(&world), [newer, whole]);
    assert!(world.disk_tree(&world.base_path(0, false)).is_empty());
    assert!(world.disk_tree(&world.base_path(2, false)).is_empty());
    assert!(world.disk_tree(b"warming").is_empty());
    let trash = world.disk_tree(b"trash");
    for bytes in [b"incomplete marker\n".as_slice(), b"different head\n", b"interrupted update\n"] {
        assert!(trash.values().any(|file| file == bytes));
    }
    let client = ready(&mut world, 1, whole, Some(whole));
    assert_eq!(steps(&world, client), [Step::Look, Step::Copy, Step::CheckOut, Step::Contents]);
    place(&mut world, client, whole);
    for (repository, tip) in [(0, unreadable), (2, mismatched)] {
        let client = ready(&mut world, repository, tip, None);
        assert!(steps(&world, client).contains(&Step::Make));
        place(&mut world, client, tip);
    }
}

#[test]
fn each_update_uses_the_probe_choice_without_falling_back() {
    let mut world = world(1, 1);
    let first = warm_first(&mut world, 0);
    for (clone_supported, by) in [(true, Copies::Clone), (false, Copies::Bytes)] {
        world.restart_with_clone_support(clone_supported);
        let client = ask(&mut world, 0, first);
        world.fail_warm_at(client, Step::Copy);
        world.run(ITERATIONS);
        let asked: Vec<_> = world
            .update(client)
            .io
            .iter()
            .filter_map(|io| match &io.op {
                Op::Base { operation, .. } => match **operation {
                    Operation::Copy { by } => Some(by),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(asked, [by], "copy is not retried with another flag");
        let Some(Warmed::Failed { failure, step, detail, .. }) = &world.update(client).warmed else {
            panic!("copy fault must fail the update");
        };
        assert_eq!((*failure, *step), (Failure::Transient, Step::Copy));
        assert_eq!(&**detail, b"scripted warm fault");
        assert_eq!(cached_heads(&world), [first]);
    }
}

fn assert_evicted(world: &World, place: usize) {
    let base = world.base_path(place, false);
    let token = base.strip_prefix(b"bases/").expect("base path");
    assert!(world.disk_tree(&[b"stores/", token].concat()).is_empty());
    assert!(world.disk_tree(&base).is_empty());
    assert!(world.disk_tree(&world.base_path(place, true)).is_empty());
}

#[test]
fn the_store_bound_prefers_unbased_stores_then_the_oldest_base() {
    let mut world = world(1, 5);
    let oldest = warm_first(&mut world, 0);
    let second = warm_first(&mut world, 1);
    let without = head(&world, 2);
    let client = ask(&mut world, 2, without);
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).warmed, Some(Warmed::NoHook { .. })));
    assert!(steps(&world, client).contains(&Step::Store));
    let third = warm_first(&mut world, 3);
    assert_eq!(cached_heads(&world), [third, second, oldest]);
    assert_evicted(&world, 2);
    write(&mut world, 0, true, b"tree/README", b"stale staging");
    world.set_repositories(0, &[4]);
    let prepare = world.submit(world.now(), Plan { pushes: 0, ..Plan::simple(0) });
    world.run(ITERATIONS);
    assert!(matches!(world.client(prepare).prepared, Some(Prepared::Ready { .. })));
    assert_eq!(cached_heads(&world), [third, second]);
    assert_evicted(&world, 0);

    let rebuilt = ready(&mut world, 0, oldest, None);
    assert_eq!(steps(&world, rebuilt), [Step::Store, Step::Look, Step::Make, Step::CheckOut, Step::Contents]);
    place(&mut world, rebuilt, oldest);
}

#[test]
fn a_store_borrowed_by_an_update_cannot_be_evicted_even_during_its_hook() {
    let mut world = world(2, 7);
    let oldest = warm_first(&mut world, 0);
    let next_oldest = warm_first(&mut world, 1);
    for repo in 2..6 {
        warm_first(&mut world, repo);
    }
    let updating = ready(&mut world, 0, oldest, Some(oldest));
    let newest = world.add_warm_hook(6);
    let other = ready(&mut world, 6, newest, None);
    assert!(cached_heads(&world).contains(&oldest));
    assert!(!cached_heads(&world).contains(&next_oldest));
    assert_evicted(&world, 1);
    world.place(other, WarmHook::Passed);
    world.place(updating, WarmHook::Passed);
    world.run(ITERATIONS);
    assert!(matches!(world.update(updating).placed, Some(Placed::Warmed { head, .. }) if head == oldest));
    assert!(matches!(world.update(other).placed, Some(Placed::Warmed { head, .. }) if head == newest));
}

#[test]
fn a_returning_remote_waits_for_its_previous_store_to_be_set_aside() {
    let mut world = with_permits(2, 7, 2);
    let oldest = warm_first(&mut world, 0);
    for repo in 1..6 {
        warm_first(&mut world, repo);
    }
    let tip = world.add_warm_hook(6);
    let replacing = ask(&mut world, 6, tip);
    pause_at(&mut world, replacing, Step::Store);
    let returning = ask(&mut world, 0, oldest);
    wait_warmed(&mut world, returning);
    assert!(matches!(world.update(returning).warmed, Some(Warmed::Ready { from: None, .. })));
    let retiring = &world.update(replacing).io[0];
    let making = &world.update(returning).io[0];
    let Op::Store { aside: Some(victim), .. } = retiring.op else { panic!("the first Store sets aside a base") };
    assert!(matches!(making.op, Op::Store { store, .. } if store == victim));
    assert!(
        making.asked >= retiring.ended.expect("the eviction settled"),
        "Store makes the old path only after its move"
    );
    wait_warmed(&mut world, replacing);
    world.place(returning, WarmHook::Passed);
    world.place(replacing, WarmHook::Passed);
    world.run(ITERATIONS);
    assert!(matches!(world.update(returning).placed, Some(Placed::Warmed { head, .. }) if head == oldest));
    assert!(matches!(world.update(replacing).placed, Some(Placed::Warmed { head, .. }) if head == tip));
}

#[test]
fn admission_refuses_invalid_busy_and_full_without_touching_disk() {
    let mut world = world(2, 3);
    let first = world.add_warm_hook(0);
    let a = ready(&mut world, 0, first, None);
    let duplicate = ask(&mut world, 0, first);
    wait_warmed(&mut world, duplicate);
    assert_eq!(world.update(duplicate).warmed, Some(Warmed::Refused { refusal: Refusal::Busy }));
    let bad = world.warm(WarmSpec { remote: Box::new([]), ..spec(&world, 0, first) });
    wait_warmed(&mut world, bad);
    assert_eq!(world.update(bad).warmed, Some(Warmed::Refused { refusal: Refusal::Invalid }));
    let second = world.add_warm_hook(1);
    let b = ready(&mut world, 1, second, None);
    let third = world.add_warm_hook(2);
    let full = ask(&mut world, 2, third);
    wait_warmed(&mut world, full);
    assert_eq!(world.update(full).warmed, Some(Warmed::Refused { refusal: Refusal::Full }));
    let prepare = world.submit(world.now(), Plan::simple(0));
    world.run_until(ITERATIONS, |world| world.client(prepare).prepared.is_some());
    assert_eq!(world.client(prepare).prepared, Some(Prepared::Refused { refusal: Refusal::Full }));
    world.place(a, WarmHook::Passed);
    world.place(b, WarmHook::Passed);
    world.run(ITERATIONS);
}

#[test]
fn warms_share_fifo_preparation_permits_with_workspaces_but_hooks_hold_none() {
    let mut world = world(3, 3);
    world.set_repositories(0, &[1]);
    let first = world.add_warm_hook(0);
    let other = world.add_warm_hook(2);
    let a = ask(&mut world, 0, first);
    pause_at(&mut world, a, Step::Look);
    let workspace = world.submit(world.now(), Plan { pushes: 0, ..Plan::simple(0) });
    world.run_until(ITERATIONS, |world| world.client(workspace).hold.is_some());
    let b = ask(&mut world, 2, other);
    wait_warmed(&mut world, a);
    assert!(matches!(world.update(a).warmed, Some(Warmed::Ready { .. })));
    assert!(world.update(b).io.is_empty(), "the older workspace goes first");
    wait_warmed(&mut world, b);
    assert!(matches!(world.update(b).warmed, Some(Warmed::Ready { .. })));
    assert!(matches!(world.client(workspace).prepared, Some(Prepared::Ready { .. })));
    assert_eq!(world.stats().most_preparing_io, 1);
    world.place(a, WarmHook::Passed);
    world.place(b, WarmHook::Passed);
    world.run(ITERATIONS);
}

fn store_sharing_world() -> (World, Plan, Commit) {
    let mut world = with_permits(2, 1, 2);
    world.set_repositories(0, &[0]);
    let plan = Plan { pushes: 0, ..Plan::simple(0) };
    let tip = world.add_warm_hook(0);
    (world, plan, tip)
}

#[test]
fn a_warm_waits_for_the_store_a_prepare_is_making() {
    let (mut world, plan, tip) = store_sharing_world();
    let prepare = world.submit(world.now(), plan);
    world.run_until(ITERATIONS, |world| world.client(prepare).hold.is_some());
    let warm = ask(&mut world, 0, tip);
    wait_warmed(&mut world, warm);
    assert!(matches!(world.update(warm).warmed, Some(Warmed::Ready { from: None, .. })));
    assert_eq!(steps(&world, warm), [Step::Look, Step::Make, Step::CheckOut, Step::Contents]);
    place(&mut world, warm, tip);
    assert!(matches!(world.client(prepare).prepared, Some(Prepared::Ready { .. })));
}

#[test]
fn a_prepare_takes_over_a_failed_warm_store_claim() {
    let (mut world, plan, tip) = store_sharing_world();
    let warm = ask(&mut world, 0, tip);
    world.fail_warm_at(warm, Step::Store);
    pause_at(&mut world, warm, Step::Store);
    let prepare = world.submit(world.now(), plan);
    world.run(ITERATIONS);
    assert!(matches!(world.update(warm).warmed, Some(Warmed::Failed { step: Step::Store, .. })));
    assert_eq!(steps(&world, warm), [Step::Store, Step::Discard]);
    assert!(matches!(world.client(prepare).prepared, Some(Prepared::Ready { .. })));
}

#[test]
fn release_cut_and_abort_at_ready_do_not_end_a_warm_hold() {
    let mut world = world(1, 1);
    let tip = world.add_warm_hook(0);
    let client = ready(&mut world, 0, tip, None);
    let hold = world.update(client).hold.expect("admitted");
    world.send(Event::Release { hold });
    world.send(Event::Cut { hold });
    world.send(Event::Abort { hold });
    world.place(client, WarmHook::Passed);
    world.run(ITERATIONS);
    assert!(matches!(world.update(client).placed, Some(Placed::Warmed { head, .. }) if head == tip));
    world.send(Event::Abort { hold });
    world.run(ITERATIONS);
}

fn abort_during_place(world: &mut World, client: u64, from: Commit) {
    world.place(client, WarmHook::Passed);
    pause_at(world, client, Step::Place);
    assert_eq!(cached_heads(world), [from]);
    let hold = world.update(client).hold.expect("admitted");
    world.send(Event::Abort { hold });
    world.run(ITERATIONS);
    assert_eq!(world.update(client).cancels, 0);
}

#[test]
fn abort_during_the_moves_still_answers_warmed() {
    let (mut world, first, _) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ready(&mut world, 0, second, Some(first));
    abort_during_place(&mut world, client, first);
    assert!(matches!(world.update(client).placed, Some(Placed::Warmed { head, .. }) if head == second));
    assert_eq!(cached_heads(&world), [second]);
}

#[test]
fn a_failed_place_forgets_the_base_and_retires_both_paths() {
    let (mut world, first, _) = warmed_world();
    let second = world.edit_main(0, b"README", b"second");
    let client = ready(&mut world, 0, second, Some(first));
    world.fail_warm_at(client, Step::Place);
    abort_during_place(&mut world, client, first);
    let Some(Placed::Failed { failure, step, detail, .. }) = &world.update(client).placed else {
        panic!("the second move failed");
    };
    assert_eq!((*failure, *step), (Failure::Transient, Step::Place));
    assert_eq!(&**detail, b"scripted second move fault");
    assert_eq!(&steps(&world, client)[4..], [Step::Check, Step::Place, Step::Retire]);
    assert!(world.bases().is_empty());
    assert!(world.disk_tree(&world.base_path(0, false)).is_empty());
    assert!(world.disk_tree(&world.base_path(0, true)).is_empty());
    let rebuilt = ready(&mut world, 0, second, None);
    assert!(steps(&world, rebuilt).contains(&Step::Make));
    place(&mut world, rebuilt, second);
}

#[test]
fn packing_at_twenty_five_counts_survives_a_pack_fault() {
    let mut world = world(1, 1);
    let tip = world.add_warm_hook(0);
    for index in 1..=25 {
        let client = ready(&mut world, 0, tip, (index != 1).then_some(tip));
        if index == 13 {
            world.fail_warm_at(client, Step::Pack);
        }
        place(&mut world, client, tip);
        let packs: Vec<_> = world
            .update(client)
            .io
            .iter()
            .filter_map(|io| match &io.op {
                Op::Base { operation, .. } => match **operation {
                    Operation::Pack { store } => Some(store),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        match index {
            13 => assert_eq!(packs, [false], "checkout and contents count toward the base"),
            25 => assert_eq!(packs, [true], "Look counts toward the store"),
            _ => assert!(packs.is_empty(), "Pack resets the counts it names even on failure"),
        }
    }
}
