//! A change uses its goal branch's head, not the pull's base (temper/docs/design/domain/forge/change/drift.md, 1).
use skein_fake_forge_domain::api as raw;
use skein_forge::api::{Commit, Op, Read, UpdateStyle, Write};
use skein_lib::Wall;
use skein_world::streams::Streams;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{LIMITS, World, changes, fake_config, translate};

const GOAL: u64 = 1;
pub(super) const BASE: &[u8] = b"temper/g1";
const FIRST: u64 = 51;
const SECOND: u64 = 52;

pub(super) fn siblings(streams: Streams, order: &[u64], pull_base_at_push: bool) -> World {
    let mut config = fake_config();
    let count = u32::try_from(order.len()).expect("number of siblings");
    config.pull_base_at_push = pull_base_at_push;
    config.limits.branches = 2 + count; // main, the goal, and each sibling
    config.limits.files = 2 + count; // method, design, and one independent edit per sibling
    config.limits.statuses = 4 * count; // original and updated heads and the base after merges
    let mut world = World::new_in(&streams, config);
    world.adopt();
    world.landing_requirements(BASE, true, true);
    world.produce_file(BASE, b"design", b"the goal's design");
    for (priority, &task) in order.iter().enumerate() {
        let branch = format!("temper/{task}");
        let branch = branch.as_bytes();
        assert_eq!(
            world.external(raw::Op::Git(raw::Git::Create { branch: branch.into(), commit: world.branch(BASE) }), 2),
            raw::Answer::Branch(raw::Created::Created)
        );
        world.push_file(branch, format!("change-{task}").as_bytes(), b"work for the goal");
        world.status(branch, raw::Check::Passed);
        let head = translate::commit(world.branch(branch));
        let ready_since = world.wall();
        let mut row = changes::change_row();
        row.task = task;
        row.change.task = task;
        row.goal = Some(GOAL);
        row.branch = branch.into();
        row.base = BASE.into();
        row.priority = i32::try_from(priority).expect("queue priority");
        row.pull = Some(world.open_pull(branch, BASE));
        row.change.state = change::State::Queued { head, ready_since };
        row.change.last_head = Some(head);
        row.change.ready_since = Some(ready_since);
        row.change.since = ready_since;
        world.event(top::Event::Change { row });
    }
    world.take_calls();
    world
}

pub(super) fn pull_base(world: &World, task: u64) -> u64 {
    let number = world.change(task).pull.expect("a sibling's pull");
    let raw::Answer::Pull(pull) = world.inspect(&raw::Read::Pull { number }) else { panic!("pull {number} is open") };
    assert_eq!(pull.base.as_ref(), BASE);
    pull.base_commit.expect("the pull's base commit")
}

fn step(world: &mut World, task: u64) -> change::Decision {
    let entry = world.now().as_nanos();
    let decision = changes::change_step_task(world, task, entry, change::Status::Passed, Box::new([]), false, false);
    assert!(!matches!(decision, change::Decision::Hold(_)), "change {task}: {decision:?}");
    let state = &world.change(task).change.state;
    assert!(!matches!(state, change::State::Held { .. }), "change {task}: {state:?}");
    decision
}

pub(super) fn land(world: &mut World, task: u64, moved: bool) {
    let base = world.branch(BASE);
    let mut updated = false;
    for _ in 0..16 {
        let decision = step(world, task);
        if let change::Decision::Effect(change::Effect::Update { base: pin, .. }) = decision {
            assert!(moved && !updated, "unexpected update for change {task}");
            assert_eq!(pin, translate::commit(base), "update must use the goal branch's current head");
            updated = true;
        }
        if let change::State::Landed { merge, .. } = world.change(task).change.state {
            assert_eq!(updated, moved, "change {task} must update if the goal branch moved");
            let head = world.branch(&world.change(task).branch);
            assert!(world.forge_mut().is_ancestor(base, head));
            let tip = world.branch(BASE);
            assert_ne!(tip, base);
            assert_eq!(merge, translate::commit(tip));
            assert_eq!(
                world.commit_file(tip, format!("change-{task}").as_bytes()),
                Some(b"work for the goal".as_slice())
            );
            return;
        }
        world.run_for(1);
    }
    panic!("change {task} did not land: {:?}", world.change(task).change.state);
}

fn merge_and_update_calls(world: &mut World) -> Vec<Write> {
    world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            Op::Write(write @ (Write::Update { .. } | Write::Merge { .. })) => Some(write),
            _ => None,
        })
        .collect()
}

#[test]
fn a_sibling_updates_and_lands_after_the_goal_branch_moves_on_both_fakes() {
    for pull_base_at_push in [true, false] {
        let mut world = siblings(Streams::new(415), &[FIRST, SECOND], pull_base_at_push);
        let first = world.change(FIRST).pull.expect("first pull");
        let second = world.change(SECOND).pull.expect("second pull");
        let before = world.branch(BASE);
        assert_eq!(pull_base(&world, SECOND), before);
        assert_eq!(step(&mut world, SECOND), change::Decision::Wait { until: None });
        land(&mut world, FIRST, false);
        let after = world.branch(BASE);
        assert_eq!(pull_base(&world, SECOND), if pull_base_at_push { before } else { after });
        land(&mut world, SECOND, true);
        assert!(matches!(merge_and_update_calls(&mut world).as_slice(), [
            Write::Merge { number: one, .. },
            Write::Update { number: two, style: UpdateStyle::Merge },
            Write::Merge { number: three, .. },
        ] if (*one, *two, *three) == (first, second, second)));
        world.check().expect("the forge world settles");
    }
}

#[test]
fn a_sibling_released_from_a_stored_pull_base_hold_updates_and_lands() {
    let mut world = siblings(Streams::new(416), &[FIRST, SECOND], true);
    let before = translate::commit(world.branch(BASE));
    land(&mut world, FIRST, false);
    let after = translate::commit(world.branch(BASE));
    let since = world.wall();
    let until = Wall::from_nanos(since.as_nanos() + LIMITS.change_policy.stall.as_nanos());
    let evidence = top::ReadBehind { read: top::BehindRead::PullBase, expected: Some(after), found: Some(before) };
    let words = format!(
        "its pull request's base reads {}, an older head of temper's (expected {}): the read may be stale or another's write",
        short_commit(before),
        short_commit(after),
    );
    let mut row = world.change(SECOND).clone();
    row.behind_wait = Some(top::BehindWait { since, until, evidence });
    row.change.state = change::State::Held {
        was: Box::new(row.change.state),
        hold: change::Hold { words: words.as_bytes().into(), ..change::Hold::new(change::Cause::Stalled, until) },
    };
    world.run_to(until);
    let (_, hot) = row.split();
    world.store_before_restart(top::Stored::ChangeHot(Box::new(hot)));
    world.restart();
    let row = world.change(SECOND);
    assert_eq!(row.behind_wait, Some(top::BehindWait { since, until, evidence }));
    let change::State::Held { hold, .. } = &row.change.state else { panic!("the stored hold") };
    assert_eq!(hold.cause, change::Cause::Stalled);
    assert_eq!(hold.words.as_ref(), words.as_bytes());
    let pull = row.pull.expect("the held change's pull");
    assert_eq!(translate::commit(pull_base(&world, SECOND)), before);
    assert_eq!(translate::commit(world.branch(BASE)), after);
    assert_ne!(before, after);
    world.take_calls();
    world.event(top::Event::ReleaseChange { task: SECOND, release: None });
    assert_eq!(step(&mut world, SECOND), change::Decision::Ready);
    assert!(world.take_calls().contains(&Op::Read(Read::Branch { branch: BASE.into() })));
    land(&mut world, SECOND, true);
    assert_eq!(world.change(SECOND).behind_wait, None);
    assert_eq!(world.change(SECOND).pull, Some(pull));
    assert!(matches!(merge_and_update_calls(&mut world).as_slice(), [
        Write::Update { number: update, style: UpdateStyle::Merge },
        Write::Merge { number: merge, .. },
    ] if (*update, *merge) == (pull, pull)));
    world.check().expect("the forge world settles");
}

fn short_commit(commit: Commit) -> String {
    const HOLD_COMMIT_BYTES: usize = 12;
    String::from_utf8_lossy(&top::commit_text(&commit)[..HOLD_COMMIT_BYTES]).into_owned()
}
