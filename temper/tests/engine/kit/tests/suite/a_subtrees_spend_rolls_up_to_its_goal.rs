//! What a goal's change spends is counted against the goal's budget, though the goal's own run spends none.
//!
//! `root_routes/opener.rs`'s `a_subtrees_spend_rolls_up_to_its_goal` rolls a delegate's spend up through a
//! sub-owner to the director; the kit's tree is the goal, its change and the change's runs.
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_subtrees_spend_rolls_up_to_its_goal() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Fix a typo").file("docs.md", "fixed"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal landed its change");
    assert_eq!(view.spent, 0, "the goal's own run spent nothing");
    assert!(view.left < view.budget, "the change's runs are counted against the goal: {view:?}");
}
