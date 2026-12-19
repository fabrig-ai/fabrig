//! Source hearing and durable lag.
use skein_fake_forge_domain::api as raw;
use skein_forge::api::{self, Commit};
use temper_engine_domain_forge::{self as top, settings as s};
use temper_engine_forge_world::{REPO, World, translate};
const POLL: u64 = 40;
fn setting(paths: &[&[u8]]) -> s::Follow {
    s::Follow {
        source: s::FollowSource {
            repository: REPO,
            branch: b"main".as_slice().into(),
            paths: paths.iter().copied().map(Box::from).collect(),
        },
        target: s::FollowTarget {
            repository: api::Repository { forge: REPO.forge, repository: 3 },
            branch: b"main".as_slice().into(),
        },
        owner: s::FollowOwner::Person(4),
        start: s::FollowStart::Owner,
        way: None,
        check: s::FollowCheck {
            workflow: b"tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Junit,
        },
    }
}
pub(super) fn world(queue: u32) -> World {
    watching(World::following(401, queue))
}
fn watching(mut world: World) -> World {
    world.keep_follow(1, Some(setting(&[b"src", b"include"])));
    world.run_for(3);
    assert!(row(&world).heard.is_some(), "first watched read establishes the baseline");
    world.take_calls();
    world
}
pub(super) fn row(world: &World) -> &top::FollowRow {
    let Some(top::Stored::Follow(row)) = world.stored().get(&top::Key::Follow { project: 5, follow: 1 }) else {
        panic!("durable follow")
    };
    row
}
pub(super) fn push(world: &mut World, path: &[u8], content: &[u8]) -> Commit {
    world.push_as(b"main", path, content, 2);
    let after = translate::commit(world.branch(b"main"));
    world.run_for(POLL);
    assert_eq!(row(world).heard, Some(after));
    after
}
fn ranges(calls: &[api::Op]) -> Vec<(Commit, Commit, u32)> {
    calls
        .iter()
        .filter_map(|op| match op {
            api::Op::Read(api::Read::Commits { before, after, page }) => Some((*before, *after, *page)),
            _ => None,
        })
        .collect()
}
#[test]
fn restart_keeps_three_entries_and_reasks_the_uncommitted_range() {
    let mut world = world(16);
    for content in [b"one".as_slice(), b"two", b"three"] {
        push(&mut world, b"src/a.c", content);
    }
    let saved = row(&world).clone();
    assert_eq!(saved.queue.len(), 3);
    world.pause_comparisons();
    world.push_as(b"main", b"include/a.h", b"four", 2);
    let after = translate::commit(world.branch(b"main"));
    world.run_for(POLL);
    assert!(world.comparisons_held() > 0);
    assert_eq!(row(&world), &saved);
    world.restart();
    assert_eq!(row(&world), &saved);
    world.release_comparisons();
    world.take_calls();
    world.run_for(POLL);
    let lag = world.follow_lag(1);
    assert_eq!(lag.count, 4);
    assert_eq!(lag.entries.get(..3), Some(saved.queue.as_ref()));
    assert_eq!(lag.entries.last().expect("reasked range").before, saved.heard.expect("cursor"));
    assert_eq!(lag.entries.last().expect("reasked range").after, after);
    assert_eq!(ranges(&world.take_calls()), [(saved.heard.expect("cursor"), after, 1)]);
    world.restart();
    world.run_for(POLL);
    assert_eq!(world.follow_lag(1), lag, "no entry queued twice");
}
#[test]
fn a_temper_merge_is_heard_with_its_pull_number() {
    use temper_engine_domain_forge_change as change;
    use temper_engine_forge_world::landings;
    let mut world = watching(World::following_with_landing(401, 16));
    let before = row(&world).heard.expect("baseline");
    assert!(world.project_landing(5, change::Way::Turn, Box::new([])));
    world.detect_manual_merges();
    world.produce_file(b"temper/51", b"src/a.c", b"own merge");
    world.status(b"temper/51", raw::Check::Passed);
    landings::ready_change(&mut world, 51, b"temper/51");
    let pull = world.change(51).pull.expect("change pull");
    let mut landing = landings::landing_row(world.change(51));
    landing.landing.task = 71;
    landing.landing.members.first_mut().expect("source member").gates = Box::new([]);
    world.event(top::Event::Landing { row: landing });
    landings::drive_landing(&mut world, 71);
    // The fake records the merge, and the connector hears its own outcome, not only a poll.
    world.run_for(2);
    let after = translate::commit(world.branch(b"main"));
    assert!(world.stored().contains_key(&top::Key::Landed(after)));
    let entry = row(&world).queue.first().expect("own merge queued");
    assert_eq!((entry.before, entry.after, entry.pull), (before, after, Some(pull)));
    assert_eq!(world.follow_lag(1).count, 1);
    assert_eq!(row(&world).heard, Some(after));
}
