//! A branch-only change waits for its gates at its own head.
use super::direct_change as direct;
use super::goal_landing::row;
use super::*;
use temper_engine_domain_forge_change::{GateKind, State, Status, Way};

const PROJECT: u32 = 1;
const STEPS: u32 = 1000;
const RULE_GATE: &str = r#"[{ number = 1, blocking = true, freshness = "clean" }]"#;

/// A turn project whose rule asks one blocking gate, judged by a check run.
fn project() -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { turn: true, person_executor: true, ..StoryLimits::default() }),
    )
    .with_landing_deployment(Box::new([]));
    world.configure_home_landing_file(PROJECT, direct::rule_file(Way::Turn, RULE_GATE, "[]", false).as_bytes());
    let mut world = goal_branch::method_with_check(world);
    goal_landing::project_plan(&mut world);
    world
}

fn at_head(world: &mut World, task: u64, producer: &engine::Assignment) -> u64 {
    let head = direct::push(world, task, producer);
    early_start::finish(world, producer, b"Add a file");
    direct::gated(world, task, head);
    head
}

fn ready(world: &mut World, task: u64, head: u64) {
    let ready = direct::state(world, task, |state| matches!(state, State::Ready { .. }));
    assert_eq!(ready.pinned_head(), Some(translate::commit(head)));
    direct::no_pull_traffic(world, head);
}

#[test]
fn a_direct_check_runs_without_forge_ci() {
    let (mut world, goal) = direct::start_project(project(), Way::Turn);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let head = at_head(&mut world, change, &producer);
    let check = reviews::next_assignment(&mut world, 2);
    let row = row(&world, change);
    let repo = world.root.forge().repository(row.repository).expect("adopted repository");
    assert!(!repo.ci);
    assert_eq!(repo.checks.as_ref(), [1]);
    assert_eq!(check.charter, producer.charter);
    assert_eq!(direct::panel(&world, change).gates[0].kind, GateKind::Check);
    assert!(matches!(row.change.state, State::Gating { .. }));
    ways::approve(&mut world, &check);
    ready(&mut world, change, head);
    assert_eq!(direct::panel(&world, change).gates[0].verdict, Status::Passed);
    cancel_task(&mut world, change);
    world.close();
}
