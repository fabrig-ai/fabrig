//! A goal of a milestone makes two named changes by its `change` tool, the second after the first: both are of
//! the way's only change recipe and land at the goal's held branch, not in main.
//! A port of `use_tools.rs`'s `a_milestone_goal_changes_by_its_only_change_recipe`.
//!
//! The port drops the task rows the world compares: the parameters of each change (its repository, its base
//! branch, the recipe's text and the models none asked), which the procedures crate's `recipe_terms` tests and
//! the ways crate's `a_change_made_from_a_recipe_carries_the_recipes_text_and_the_first_line_of_its_words_as_its_title`
//! keep; the choice of the recipe (`a_tool_starts_the_recipe_its_task_names_or_its_only_one_and_otherwise_lists_what_it_may`);
//! and the second change's wait for the first, which the procedures crate's
//! `a_changes_after_names_a_task_or_an_earlier_change_of_its_call_and_a_name_is_used_once` keeps. It keeps what
//! is seen: the changes' recipe on their pages, that both ended done, and where their files landed.
use temper_engine_kit::{Act, Ask, CallAnswer, D, GOAL, MILESTONE, Who, deploy};

#[test]
fn a_goals_named_changes_land_at_its_held_branch_the_second_after_the_first() {
    let mut d = deploy();
    let milestone = d.work(&MILESTONE, Ask::words("Polish the examples"));
    d.next(Who::Charter("goal"), Act::Wait);
    let goal = d.work(&GOAL, Ask::words("Polish the first examples").into(milestone));
    d.run_until_quiet();
    let call = D::makes_changes(&[
        ("first", "Polish the first example", &[]),
        ("second", "Polish the second example", &["first"]),
    ]);
    let CallAnswer::Delegated(made) = d.call_from(goal, call) else { panic!("the changes were made") };
    let [first, second] = made.iter().map(|made| made.task).collect::<Vec<_>>()[..] else { panic!("two changes") };
    for change in [first, second] {
        assert_eq!(d.task(change).recipe.as_deref(), Some(b"change".as_slice()), "the way's only change recipe");
        assert!(d.task(change).done, "change {change} ended: {:?}", d.task(change).result);
    }
    let branch = d.branch_of(goal).expect("the goal holds a branch");
    assert_eq!(branch.as_ref(), format!("temper/{milestone}/g{goal}").as_bytes());
    for change in [first, second] {
        let path = format!("kit/{change}.md");
        assert!(d.file(&branch, path.as_bytes()).is_some(), "{path} landed at the goal's branch");
        assert_eq!(d.file(b"main", path.as_bytes()), None, "{path} is not in main before the goal lands");
    }
    d.close();
}
