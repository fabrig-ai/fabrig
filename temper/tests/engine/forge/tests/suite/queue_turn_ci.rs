//! A queue owner keeps its turn through a clean update and CI at its new head
//! (temper/docs/design/domain/forge/queues.md, opening list;
//! temper/docs/design/domain/forge/change/stalls.md, 2.4).
use skein_fake_forge_domain::api as raw;
use skein_forge::api::{Commit, Op, UpdateStyle, Write};
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{World, changes, translate};

const SEED: u64 = 17;
const PROJECT: u32 = 5;
const OWNER: u64 = 51;
const FOLLOWER: u64 = 52;
const OWNER_BRANCH: &[u8] = b"temper/51";
const FOLLOWER_BRANCH: &[u8] = b"temper/52";
const BASE: &[u8] = b"main";
const DECLARATION: &[u8] = b"ci/build";
const PASS: &[u8] = b"wait 2m run 10s pass";
const FAIL: &[u8] = b"wait 2m run 10s fail";
const POLL_SECONDS: u64 = 10; // Within the client's poll_max, as in runner_wait.rs.
const MINUTE: u64 = 60;
// More than the two-minute declaration plus its ten-second execution and readback.
const LANDING_POLLS: u64 = 16;
const EQUAL: i32 = 1;
const HIGHER: i32 = 0;

#[derive(Debug)]
struct Step {
    decision: change::Decision,
    wake_follower: bool,
}

// Like changes::change_step_task, but keep the wakes from the decision as well
// as from its commit: a scripted root must not wait for another timer to act on them.
fn step(world: &mut World, task: u64) -> Step {
    world.take_seen();
    world.event(top::Event::StepChange {
        task,
        entry: world.now().as_nanos(),
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
    });
    world.run_for(1);
    let mut decided = None;
    let mut wake_follower = false;
    for request in world.take_seen() {
        match request {
            top::Request::ChangeDecision { task: decided_task, decision, entry, .. } if decided_task == task => {
                decided = Some((decision, entry));
            }
            top::Request::WakeProcedure { task: FOLLOWER } => wake_follower = true,
            _ => {}
        }
    }
    let (decision, entry) = decided.expect("the scripted change step makes a decision");
    if let Some(entry) = entry {
        world.event(top::Event::Committed { entry });
        world.run_for(1);
    }
    wake_follower |= follower_woken(world);
    world.take_seen();
    Step { decision, wake_follower }
}

#[derive(Clone, Copy)]
enum Start {
    Queued,
    Checking,
}

fn change_with_pull(world: &mut World, task: u64, branch: &[u8], start: Start) -> u64 {
    let pull = world.open_pull(branch, BASE);
    world.status(
        branch,
        match start {
            Start::Queued => raw::Check::Passed,
            Start::Checking => raw::Check::Pending,
        },
    );
    let head = translate::commit(world.branch(branch));
    let ready_since = world.wall();
    let mut row = changes::change_row();
    row.task = task;
    row.change.task = task;
    row.branch = branch.into();
    row.pull = Some(pull);
    row.priority = EQUAL;
    row.change.last_head = Some(head);
    row.change.since = ready_since;
    row.change.state = match start {
        Start::Queued => {
            row.change.ready_since = Some(ready_since);
            change::State::Queued { head, ready_since }
        }
        Start::Checking => change::State::Checking { head },
    };
    world.event(top::Event::Change { row });
    pull
}

struct Queue {
    world: World,
    owner_pull: u64,
    follower_pull: u64,
    updated: Commit,
}

fn checking_after_update(declaration: &[u8], follower: Start) -> Queue {
    let mut world = World::with_check_cue(SEED, raw::Cue::Declared { path: DECLARATION.into() });
    world.adopt();
    world.produce_file(OWNER_BRANCH, DECLARATION, declaration);
    let owner_pull = change_with_pull(&mut world, OWNER, OWNER_BRANCH, Start::Queued);
    world.run_for(1); // The follower's first-ready time is later.
    world.produce(FOLLOWER_BRANCH);
    let follower_pull = change_with_pull(&mut world, FOLLOWER, FOLLOWER_BRANCH, follower);
    world.push_file(BASE, b"base", b"base moved");
    let head = translate::commit(world.branch(OWNER_BRANCH));
    let base = translate::commit(world.branch(BASE));
    assert_eq!(step(&mut world, OWNER).decision, change::Decision::Effect(change::Effect::Update { head, base }));
    let updated = translate::commit(world.branch(OWNER_BRANCH));
    assert_ne!(updated, head);
    assert!(matches!(step(&mut world, OWNER).decision, change::Decision::Wait { .. }));
    Queue { world, owner_pull, follower_pull, updated }
}

fn follower_woken(world: &World) -> bool {
    world.seen().iter().any(|request| matches!(request, top::Request::WakeProcedure { task: FOLLOWER }))
}

fn owner_step(world: &mut World) -> Step {
    // Service wakes from delivery and polling before measuring this step's wakes.
    if follower_woken(world) {
        assert_follower_waits(world);
    }
    step(world, OWNER)
}

fn assert_follower_waits(world: &mut World) {
    let read = step(world, FOLLOWER);
    assert_eq!(
        read.decision,
        change::Decision::Wait { until: None },
        "follower stepped while owner was {:?}",
        world.change(OWNER).change.state
    );
    let follower = &world.change(FOLLOWER).change;
    assert!(matches!(follower.state, change::State::Queued { .. }));
    assert!(!follower.owns_turn);
}

fn assert_owner_checking(world: &World, updated: Commit) {
    let owner = &world.change(OWNER).change;
    assert_eq!(owner.state, change::State::Checking { head: updated });
    assert!(owner.owns_turn, "a clean update must keep the owner's turn at {updated:?}");
}

fn landing_writes(world: &mut World) -> Vec<Write> {
    world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            Op::Write(write @ (Write::Update { .. } | Write::Merge { .. })) => Some(write),
            _ => None,
        })
        .collect()
}

fn finish_landing(world: &mut World, task: u64, head: Commit) -> Step {
    let mut first = false;
    for _ in 0..LANDING_POLLS {
        let observed = if task == OWNER { owner_step(world) } else { step(world, task) };
        assert!(!matches!(observed.decision, change::Decision::Hold(_)), "change {task}: {:?}", observed.decision);
        let change = &world.change(task).change;
        match change.state {
            change::State::First { head: checked, .. } => {
                assert_eq!(checked, head);
                assert!(change.owns_turn);
                first = true;
            }
            change::State::Landed { merge, .. } => {
                assert!(first, "change {task} must pass CI and become First before merging");
                assert_eq!(change.updates, 1);
                assert!(!change.owns_turn);
                assert_eq!(merge, translate::commit(world.branch(BASE)));
                return observed;
            }
            _ => {}
        }
        if observed.wake_follower && task == OWNER {
            assert_follower_waits(world);
        }
        world.run_for(POLL_SECONDS);
    }
    panic!("change {task} did not land: {:?}", world.change(task).change.state);
}

fn follower_takes_turn(world: &mut World, wake: bool) -> Commit {
    assert!(wake, "releasing the turn must wake the follower in the same step");
    let head = translate::commit(world.branch(FOLLOWER_BRANCH));
    let base = translate::commit(world.branch(BASE));
    assert_eq!(step(world, FOLLOWER).decision, change::Decision::Effect(change::Effect::Update { head, base }));
    assert!(world.change(FOLLOWER).change.owns_turn);
    translate::commit(world.branch(FOLLOWER_BRANCH))
}

#[test]
fn a_clean_update_keeps_the_turn_through_ci() {
    for priority in [EQUAL, HIGHER] {
        let mut queue = checking_after_update(PASS, Start::Queued);
        // A priority change after election must not dislodge the owner.
        queue.world.event(top::Event::Priority { task: FOLLOWER, priority });
        owner_lands_first(queue);
    }
}

#[test]
fn a_follower_becoming_green_cannot_displace_the_owner() {
    let mut queue = checking_after_update(PASS, Start::Checking);
    queue.world.event(top::Event::Priority { task: FOLLOWER, priority: HIGHER });
    queue.world.status(FOLLOWER_BRANCH, raw::Check::Passed);
    assert_eq!(step(&mut queue.world, FOLLOWER).decision, change::Decision::Ready);
    owner_lands_first(queue);
}

#[test]
fn failing_ci_passes_the_turn_to_the_follower() {
    let Queue { mut world, owner_pull, follower_pull, updated } = checking_after_update(FAIL, Start::Queued);
    assert_follower_waits(&mut world);
    let repair = failed_ci(&mut world, updated);
    let follower = follower_takes_turn(&mut world, repair.wake_follower);
    world.status(FOLLOWER_BRANCH, raw::Check::Passed);
    finish_landing(&mut world, FOLLOWER, follower);
    assert!(matches!(landing_writes(&mut world).as_slice(), [
        Write::Update { number: one, style: UpdateStyle::Merge },
        Write::Update { number: two, style: UpdateStyle::Merge },
        Write::Merge { number: three, head, .. },
    ] if (*one, *two, *three, *head) == (owner_pull, follower_pull, follower_pull, follower)));
    world.check().expect("the forge world settles");
}

fn failed_ci(world: &mut World, updated: Commit) -> Step {
    for _ in 0..LANDING_POLLS {
        world.run_for(POLL_SECONDS);
        let observed = owner_step(world);
        if matches!(observed.decision, change::Decision::Delegate(change::Delegate::Repair(_))) {
            let change = &world.change(OWNER).change;
            assert!(matches!(change.state, change::State::Repairing { .. }));
            assert!(!change.owns_turn);
            return observed;
        }
        assert!(matches!(observed.decision, change::Decision::Wait { .. }), "{observed:?}");
        assert_owner_checking(world, updated);
        if observed.wake_follower {
            assert_follower_waits(world);
        }
    }
    panic!("the failed check at {updated:?} did not ask for a repair");
}

fn owner_lands_first(queue: Queue) {
    let Queue { mut world, owner_pull, follower_pull, updated } = queue;
    assert_eq!(landing_writes(&mut world), [Write::Update { number: owner_pull, style: UpdateStyle::Merge }]);
    assert_follower_waits(&mut world);
    assert_owner_checking(&world, updated);
    for _ in 0..MINUTE / POLL_SECONDS {
        world.run_for(POLL_SECONDS);
        let poll = owner_step(&mut world);
        assert!(matches!(poll.decision, change::Decision::Wait { .. }));
        if poll.wake_follower {
            assert_follower_waits(&mut world);
        }
        assert_owner_checking(&world, updated);
    }
    assert_follower_waits(&mut world);
    assert_owner_checking(&world, updated);
    assert_eq!(landing_writes(&mut world), []);
    let Some(top::Document::Changes(view)) = world.document(PROJECT, top::changes_subject(PROJECT)) else {
        panic!("the project has a changes view");
    };
    let tasks: Vec<_> = view
        .queues
        .iter()
        .filter(|queue| queue.branch.as_ref() == BASE)
        .flat_map(|queue| queue.changes.iter().map(|row| row.task))
        .collect();
    assert_eq!(tasks, [OWNER, FOLLOWER]);

    let landed = finish_landing(&mut world, OWNER, updated);
    let follower = follower_takes_turn(&mut world, landed.wake_follower);
    world.status(FOLLOWER_BRANCH, raw::Check::Passed);
    finish_landing(&mut world, FOLLOWER, follower);
    assert!(matches!(landing_writes(&mut world).as_slice(), [
            Write::Merge { number: first, head: checked, .. },
            Write::Update { number: second, style: UpdateStyle::Merge },
            Write::Merge { number: third, head: other, .. },
        ] if (*first, *checked, *second, *third, *other) == (owner_pull, updated, follower_pull, follower_pull, follower)));
    world.check().expect("the forge world settles");
}
