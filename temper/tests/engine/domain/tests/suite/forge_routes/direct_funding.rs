//! A goal under a milestone is funded for its direct landing below it, whatever its own budget is
//! (temper/docs/design/domain/forge/change/direct.md, 4, *Made below its goal*).
use super::direct_change;
use super::direct_turn::{await_landing_end, candidate, hello, land_job, landing, move_train, ready_change};
use super::goal_branch::branch_tip;
use super::goal_landing::row;
use super::milestones::{branch_milestone, goal_with_budget, method};
use super::*;
use jig_domain_contract::settings::Budgets;
use temper_engine_domain_forge_change::Way;

const BATCH: u16 = 2;
const CHANGE: &[u8] = br#"{"words":"Add a file","landing":"goal"}"#;

/// A milestone's world whose landing rule asks no pull request, so a goal's changes land directly.
pub(super) fn world() -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        1200,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(3),
            spec_bytes: Some(1024),
            delegation_depth: Some(5),
            turn: true,
            land_job: true,
            goal_report_words: Some(512),
            result_bytes: Some(512),
            person_executor: true,
            merge_kind: true,
            merge_authority: true,
            batch: Some(BATCH),
            forge_branches: Some(8),
            forge_commits: Some(48),
            ..StoryLimits::default()
        }),
    )
    .with_landing_deployment(Box::new([]));
    let file = format!("{}batch = {BATCH}\n", direct_change::file(Way::Turn, false, false));
    world.configure_home_landing_file(1, file.as_bytes());
    let mut world = method(world);
    let event = hello(&world);
    world.send(event);
    world.root.hold_landings(true);
    world
}

fn left(world: &World, task: u64) -> u64 {
    let numbers = live_task(world, task).numbers;
    numbers.budget.saturating_sub(numbers.spent + numbers.spent_below + numbers.reserved)
}

/// Land one ready change below a milestone's goal; return the goal and the landing task's budget.
fn land_below(world: &mut World, budget: u64) -> (engine::Assignment, u64) {
    let milestone = branch_milestone(world, b"Store shape");
    let goal = goal_with_budget(world, 181, milestone, true, b"Make a small fix on my branch", budget);
    let change = ready_change(world, &goal, 94, CHANGE, b"first");
    let branch = row(world, change).base;
    assert_ne!(branch.as_ref(), b"main", "the change lands below its goal");
    let before = branch_tip(world, &branch);
    let left_before = left(world, goal.task);
    world.release_landings();
    let (job, _, task) = land_job(world);
    assert!(landing(world, task).direct);
    assert_eq!(live_task(world, task).requester, tasks::Party::Task(goal.task));
    let row = row(world, change);
    assert!(world.root.forge().forming_refusal(row.repository, &row.base).is_none(), "no refusal on the train");
    while let Some(fact) = world.root.pop_fact() {
        assert!(!matches!(fact, engine::Fact::LandingRefused { .. }), "refused: {fact:?}");
    }
    let funded = live_task(world, task).numbers.budget;
    assert!(funded <= left_before, "the landing is cut to what the goal had left");
    if world.root.deployment().budgets == Budgets::On {
        assert!(funded > 0, "a landing with budgets on is funded");
        assert_eq!(left(world, goal.task), left_before - funded, "the goal paid for its landing");
    } else {
        assert_eq!(left_before, 0, "the goal holds no budget of its own");
    }
    let commit = candidate(world, task);
    move_train(world, &job, &branch, commit);
    prepared_landing::landed(world, change);
    assert_eq!(branch_tip(world, &branch), commit);
    assert_ne!(commit, before);
    await_landing_end(world, task);
    (goal, funded)
}

#[test]
fn a_goal_without_a_budget_lands_directly_below_itself_with_budgets_off() {
    let mut world = world();
    budgets_off(&mut world, 179);
    land_below(&mut world, 0);
    world.close();
}

#[test]
fn a_goal_with_a_budget_pays_for_its_direct_landing_with_budgets_on() {
    let mut world = world();
    set_budgets(&mut world, 179, Budgets::On);
    let (_, funded) = land_below(&mut world, 300);
    assert!(funded > 0 && funded <= 300, "{funded} of the goal's 300");
    world.close();
}
