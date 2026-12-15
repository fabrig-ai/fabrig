//! The branch-only route through a change (temper/docs/design/domain/forge/change/direct.md, 2–4 and 6).
use super::goal_landing::{ended, mine, row};
use super::*;
use skein_forge::api::{Read, Write as ForgeWrite};
use temper_engine_domain_forge_change::{Cause, State, Status, Way};
use temper_protocol_temper_dir::LANDING_TOML;

const PROJECT: u32 = 1;
const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const OWNER: u64 = 1;
const WRITER: u64 = 2;
const OUTSIDE: u64 = 1;
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const GOAL_CHANGE: &[u8] = br#"{"words":"Add a file","landing":"goal"}"#;

fn file(way: Way, review: bool, pull_request: bool) -> String {
    let gates = if review { r#"[{ number = 1, blocking = true, freshness = "clean" }]"# } else { "[]" };
    rule_file(way, gates, "[]", pull_request)
}

pub(super) fn rule_file(way: Way, gates: &str, approvals: &str, pull_request: bool) -> String {
    let mode = if way == Way::Turn { "turn" } else { "queue" };
    format!(
        r#"format = 1

[[rules]]
pattern = {{ segments = ["branch"], last = "exact", value = "main" }}
enforce = true
ci = true
up_to_date = true
gates = []
approvals = []

[[rules]]
pattern = {{ segments = ["branch", "temper"], last = "open", value = "" }}
enforce = true
pull_request = {pull_request}
ci = {pull_request}
up_to_date = {pull_request}
gates = {gates}
approvals = {approvals}

[landing]
by = "{mode}"
"#,
    )
}

fn project(way: Way, review: bool, repository_goal: bool) -> (World, engine::Assignment) {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { turn: way == Way::Turn, ..StoryLimits::default() }),
    )
    .with_landing_deployment(Box::new([]));
    world.configure_home_landing_file(PROJECT, file(way, review, false).as_bytes());
    let mut world =
        if repository_goal { goal_branch::direct_method(world, b"goal") } else { goal_branch::method(world) };
    if !repository_goal {
        goal_landing::project_plan(&mut world);
    }
    start_project(world, way)
}

pub(super) fn start_project(mut world: World, way: Way) -> (World, engine::Assignment) {
    world.send(protocol::hello_slots(CHANNEL, 3, Box::new([])));
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::Ready);
    assert_eq!(world.root.forge().landing_way(PROJECT), way);
    if way == Way::Turn {
        world.root.hold_landings(true);
    }
    (world, goal)
}

fn request(world: &mut World, goal: &engine::Assignment, input: &[u8]) -> (u64, engine::Assignment) {
    world.forge_reads = Some(Vec::new());
    let answer = mine(world, goal, 94, input);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("change admitted: {answer:?}") };
    let [change] = made.as_ref() else { panic!("one change") };
    let producer = questions::next_producer(world, change.task);
    assert_eq!(row(world, change.task).change.state, State::Producing { requested: true });
    (change.task, producer)
}

pub(super) fn goal_change(world: &mut World, goal: &engine::Assignment) -> (u64, engine::Assignment) {
    let (task, producer) = request(world, goal, GOAL_CHANGE);
    let row = row(world, task);
    assert_eq!(row.base.as_ref(), format!("temper/{0}/g{0}", goal.task).as_bytes());
    assert!(row.direct, "the choice is made before the producer pushes");
    assert_eq!(row.pull, None);
    (task, producer)
}

pub(super) fn push(world: &mut World, task: u64, producer: &engine::Assignment) -> u64 {
    let row = row(world, task);
    let base = goal_branch::branch_tip(world, &row.base);
    let head = world.worker_commit(base, b"added", b"the change");
    world.run_push(producer, &row.branch, head, WRITER);
    head
}

pub(super) fn state(world: &mut World, task: u64, condition: impl Fn(&State) -> bool) -> State {
    for _ in 0..STEPS {
        let current = row(world, task).change.state;
        if condition(&current) {
            return current;
        }
        world.tick();
    }
    panic!("change {task} at {:?}", row(world, task).change.state);
}

pub(super) fn gated(world: &mut World, task: u64, head: u64) {
    let gating = state(world, task, |state| matches!(state, State::Gating { .. }));
    assert_eq!(gating.pinned_head(), Some(translate::commit(head)));
}

pub(super) fn queued_first(world: &mut World, task: u64, head: u64) {
    let queued = state(world, task, |state| matches!(state, State::Queued { .. }));
    assert_eq!(queued.pinned_head(), Some(translate::commit(head)));
    let first = state(world, task, |state| matches!(state, State::First { .. }));
    assert_eq!(first.pinned_head(), Some(translate::commit(head)));
    for _ in 0..8 {
        world.tick();
        assert_eq!(row(world, task).change.state, first, "the change keeps its turn without a merge");
    }
}

pub(super) fn panel(world: &World, task: u64) -> forge_top::Panel {
    world
        .root
        .forge()
        .panel(task, people::ApplicationScope::Project(PROJECT), world.env.wall, &world.env.limits.forge)
        .expect("visible change panel")
}

pub(super) fn no_pull_traffic(world: &World, head: u64) {
    let reads = world.forge_reads.as_ref().expect("record reads");
    for (_, read) in reads {
        assert!(!matches!(read, Read::PullFor { .. } | Read::Pull { .. } | Read::Reviews { .. }), "{read:?}");
        assert_ne!(*read, Read::Checks { commit: translate::commit(head) });
    }
    for write in &world.writes {
        assert!(
            !matches!(
                write,
                ForgeWrite::OpenPull { .. }
                    | ForgeWrite::Reopen { .. }
                    | ForgeWrite::Update { .. }
                    | ForgeWrite::Merge { .. }
                    | ForgeWrite::Rerun { .. }
            ),
            "{write:?}"
        );
    }
}

fn no_pull(world: &mut World, task: u64) {
    let row = row(world, task);
    assert_eq!(row.pull, None);
    assert_eq!(
        world.external(
            OWNER,
            raw::Op::Read(raw::Read::OpenPulls { head: Some(row.branch), base: Some(row.base), page: 1, limit: 1 })
        ),
        raw::Answer::Pulls(Box::new([])),
        "the forge itself kept no pull for those branches"
    );
}

#[test]
fn a_direct_change_waits_at_first_after_gating_and_queuing() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    queued_first(&mut world, task, head);
    let first = row(&world, task).change;
    let through = world.env.wall.as_nanos() + world.env.limits.forge.change_policy.stall.as_nanos();
    for _ in 0..400 {
        world.tick();
    }
    assert!(world.env.wall.as_nanos() > through, "wait past a normal change stall");
    assert_eq!(row(&world, task).change.state, first.state);
    // A replacement rule requiring a pull, CI and a fresh base cannot change this route.
    world.advance_home_file(LANDING_TOML, file(Way::Queue, false, true).as_bytes());
    let row_before = row(&world, task);
    let forge = world.root.forge();
    let repository = forge.repository(row_before.repository).expect("adopted repository");
    assert!(forge.held_requires(repository, &row_before.base, forge_top::Touched::UNKNOWN).pull_request);
    assert!(row(&world, task).direct, "policy edits cannot change the route");
    let panel = panel(&world, task);
    assert_eq!(panel.step, forge_top::PanelStep::First);
    assert_eq!(panel.pull, None);
    assert!(!panel.ci_required);
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    world.close();
}

#[test]
fn a_direct_review_runs_at_the_pushed_head_before_its_turn() {
    let (mut world, goal) = project(Way::Queue, true, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    let review = reviews::next_assignment(&mut world, 2);
    reviews::assert_review_head(&world, &review, translate::commit(head));
    assert_eq!(live_task(&world, review.task).requester, tasks::Party::Task(task));
    assert!(matches!(row(&world, task).change.state, State::Gating { .. }));
    ways::approve(&mut world, &review);
    queued_first(&mut world, task, head);
    assert!(row(&world, task).verdicts.iter().any(|gate| gate.number == 1 && gate.status == Status::Passed));
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    world.close();
}

#[test]
fn a_direct_change_under_the_turn_is_ready_without_a_pull() {
    let (mut world, goal) = project(Way::Turn, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    let ready = state(&mut world, task, |state| matches!(state, State::Ready { .. }));
    assert_eq!(ready.pinned_head(), Some(translate::commit(head)));
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    cancel_task(&mut world, task);
    world.close();
}

pub(super) fn hint(world: &mut World, change: skein_forge::api::Change) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint { repository: forge_world::REPO, change, key: None },
    })));
}

pub(super) fn held(world: &mut World, task: u64, cause: Cause) {
    let held = state(world, task, |state| matches!(state, State::Held { .. }));
    assert!(matches!(&held, State::Held { hold, .. } if hold.cause == cause), "{held:?}");
    for _ in 0..STEPS {
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) {
            return;
        }
        world.tick();
    }
    panic!("the task did not take its hold");
}

pub(super) fn release(world: &mut World, goal: &engine::Assignment, task: u64) {
    let revision = live_task(world, task).revisions.hold;
    let answer = world.scripted_call(goal, 95, engine::Tool::Release { target: task, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
}

fn at_first(world: &mut World, goal: &engine::Assignment) -> (u64, u64) {
    let (task, producer) = goal_change(world, goal);
    let head = push(world, task, &producer);
    early_start::finish(world, &producer, b"Add a file");
    gated(world, task, head);
    queued_first(world, task, head);
    (task, head)
}

#[test]
fn a_moved_direct_branch_holds_then_releases_to_gating_at_the_new_head() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, old) = at_first(&mut world, &goal);
    let branch = row(&world, task).branch;
    let head = fake::advance(&mut world.fake, &world.fake_env, REPO, &branch, b"moved", b"external push", OUTSIDE)
        .expect("outside actor can push the branch");
    hint(&mut world, skein_forge::api::Change::BranchMoved { branch, head: translate::commit(head), actor: OUTSIDE });
    held(&mut world, task, Cause::BranchMoved);
    assert_eq!(row(&world, task).change.last_head, Some(translate::commit(old)));
    release(&mut world, &goal, task);
    gated(&mut world, task, head);
    assert_eq!(row(&world, task).change.last_head, Some(translate::commit(head)));
    no_pull_traffic(&world, old);
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    world.close();
}

#[test]
fn a_cancelled_direct_change_deletes_its_branch_and_touches_no_pull() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, head) = at_first(&mut world, &goal);
    let branch = row(&world, task).branch;
    no_pull(&mut world, task);
    let writes = world.writes.len();
    cancel_task(&mut world, task);
    assert_eq!(world.fake.branch(REPO, &branch), None);
    let goal_issue = world.root.forge().issue(goal.task).and_then(|issue| issue.number).expect("goal issue");
    let cleanup = world.writes[writes..].iter().filter(|write| {
        !matches!(write, ForgeWrite::Post { number, .. } | ForgeWrite::Edit { number, .. } if *number == goal_issue)
    });
    assert_eq!(cleanup.collect::<Vec<_>>(), [&ForgeWrite::DeleteBranch { branch }]);
    no_pull_traffic(&world, head);
    world.close();
}

#[test]
fn a_contained_direct_head_ends_with_no_change_before_its_turn() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    let base = row(&world, task).base;
    let descendant = world.worker_commit(head, b"descendant", b"the goal contains the producer's head");
    world.run_push(&goal, &base, descendant, WRITER);
    early_start::finish(&mut world, &producer, b"Add a file");
    state(&mut world, task, |state| {
        assert!(!matches!(state, State::Queued { .. } | State::First { .. }));
        matches!(state, State::NoChange { .. })
    });
    for _ in 0..STEPS {
        if ended(&world, task).is_some() {
            break;
        }
        world.tick();
    }
    assert!(ended(&world, task).is_some(), "contained change ended");
    assert_eq!(world.fake.branch(REPO, &base), Some(descendant));
    no_pull_traffic(&world, head);
    world.close();
}

#[test]
fn the_same_project_still_opens_a_pull_for_main() {
    let (mut world, goal) = project(Way::Queue, false, true);
    let (task, producer) = request(&mut world, &goal, br#"{"words":"Add a file"}"#);
    assert_eq!(row(&world, task).base.as_ref(), MAIN);
    assert!(!row(&world, task).direct);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    state(&mut world, task, |state| matches!(state, State::Checking { .. }));
    let row = row(&world, task);
    let Some(number) = row.pull else { panic!("main's pull request is recorded") };
    let raw::Answer::Pull(pull) = world.external(OWNER, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("main's pull request exists on the forge")
    };
    assert_eq!(pull.commit, head);
    assert_eq!(pull.base.as_ref(), MAIN);
    assert_eq!(pull.state, raw::State::Open);
    assert!(panel(&world, task).ci_required);
    world.close();
}
