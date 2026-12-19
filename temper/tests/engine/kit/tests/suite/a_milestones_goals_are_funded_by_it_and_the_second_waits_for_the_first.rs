//! The goals a milestone gathers are asked for and funded by it, and a goal started after another waits for it.
//!
//! A port of the client world's `milestone_tools::a_person_fills_and_concludes_a_milestone_with_a_waiting_goal`.
//! The port keeps who the goals are asked for and funded by and the second's wait; the conclusion lands the
//! goals whole (`a_milestone_holding_a_branch_lands_its_goals_whole`), and the ctl's `milestone whole` and
//! `milestone show` prints, with the key's replay, are step tests of `temper-client-tools` (`jig::milestone`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, Budgets, GOAL, MILESTONE, deploy};

#[test]
fn a_milestones_goals_are_funded_by_it_and_the_second_waits_for_the_first() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let milestone = d.work(&MILESTONE, Ask::words("Store shape").budget(400));
    let first = d.work(&GOAL, Ask::words("S1 Draft the layout").budget(10).into(milestone));
    let second = d.work(&GOAL, Ask::words("S2 Check the layout").budget(10).into(milestone).after(&[first]));
    assert_eq!(d.delegates_of(milestone), [first, second], "the milestone gathers both");
    for goal in [first, second] {
        assert!(d.is_funded_by(goal, milestone), "goal {goal} is asked for and funded by the milestone");
    }
    let PhaseLine::Waiting { dependencies, .. } = d.task(second).phase else { panic!("the second goal waits") };
    assert_eq!(dependencies.as_slice(), [first]);
    d.close();
}
