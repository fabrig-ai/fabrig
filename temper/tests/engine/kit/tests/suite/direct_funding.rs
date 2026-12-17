//! A goal under a milestone is funded for its landing, whatever its own budget is: two ports of
//! `forge_routes/direct_funding.rs` in the engine domain world.
//!
//! The ports drop what the kit does not look at: the custom branch milestone and the direct-turn landing file
//! (the stock milestone lands a goal's change into the goal's branch and then the goal itself), the land
//! request and the train, and the refusal facts. The goal's budget is 40 000, not 300: the stock's runs and its
//! change are priced as a deployment prices them, and a goal with less is held for its budget before it starts.
//! What the goal's landing is, is read off the task tree: the goal's one delegate that is no recipe's. The
//! landing is funded with what the goal has left once its change has ended and returned its own share, so the
//! goal's left before the landing is read while the landings are held, and the landing may exceed it.
use temper_engine_kit::{Ask, Budgets, D, GOAL, MILESTONE, TaskView, deploy};

/// The milestone's budget, above the goal's.
const MILESTONE_BUDGET: u64 = 100_000;
/// A goal's budget with budgets on.
const FUNDED: u64 = 40_000;

/// What `land_below` read.
struct Landed {
    goal: TaskView,
    /// What the goal had left while its landings were held.
    held: u64,
    landing: TaskView,
}

/// The goal's landing: its delegate the stock made from no recipe, as against its changes.
fn landing(d: &mut D, goal: u64) -> Option<u64> {
    d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_none())
}

/// A milestone with its landings held, a goal under it with one file and `budget`; release the landings and
/// read the landing as it appears. Both then run to the end: the file is in main.
fn land_below(d: &mut D, budget: u64) -> Landed {
    let milestone = d.work(&MILESTONE, Ask::words("Store shape").budget(MILESTONE_BUDGET));
    d.hold_landings(true);
    let goal = d.work(&GOAL, Ask::words("Make a small fix").file("first.md", "one").budget(budget).into(milestone));
    d.run_until_quiet();
    assert_eq!(landing(d, goal), None, "the held landings make none");
    assert!(d.file(b"main", b"first.md").is_none(), "nothing has landed");
    let held = d.task(goal).left;
    d.hold_landings(false);
    d.run_until("the goal's landing exists", |d| landing(d, goal).is_some());
    let landing = landing(d, goal).expect("the landing exists");
    let landing = d.task(landing);
    let goal_view = d.task(goal);
    let landed = Landed { goal: goal_view, held, landing };
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "the file is in main");
    landed
}

#[test]
fn a_goal_without_a_budget_lands_directly_below_itself_with_budgets_off() {
    let mut d = deploy();
    let landed = land_below(&mut d, 0);
    assert_eq!(landed.held, 0, "the goal holds no budget of its own");
    assert_eq!(landed.landing.budget, 0, "the landing is funded with nothing");
    assert_eq!(landed.goal.left, 0);
}

#[test]
fn a_goal_with_a_budget_pays_for_its_direct_landing_with_budgets_on() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let landed = land_below(&mut d, FUNDED);
    let funded = landed.landing.budget;
    assert!(funded > 0 && funded <= FUNDED, "{funded} of the goal's {FUNDED}");
    assert!(
        landed.goal.left + funded <= FUNDED,
        "the goal's {} left and the landing's {funded} are the goal's {FUNDED}",
        landed.goal.left
    );
    assert!(landed.goal.left < landed.held, "the goal's left fell from {} to {}", landed.held, landed.goal.left);
}
