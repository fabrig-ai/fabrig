//! A finite goal's durable outcomes, including a process cut. A lasting fault is told by the kit's
//! `a_goal_whose_forge_refuses_for_good_holds_naming_the_fault`.
use super::*;
use temper_engine_domain_world::ends::{Bound, Expect};

const BOUND: Bound = Bound { minutes: 10, steps: 4000 };

#[test]
fn a_finite_goal_ends_within_its_bound_across_a_restart() {
    let (mut world, goal, branch) = goal_world(4);
    world.ends.expect(goal.task, Expect::Ends, BOUND).expect("nonzero bound");
    world.ends.faults_stop(world.env.now);
    let (change, producer) = make_change(&mut world, &goal, 93, "Finite change");
    park_goal(&mut world, &goal);
    produce(&mut world, change, &branch, &producer, b"Finite change");
    let (closer, landing) = finish_closing(&mut world, goal.task, &branch);
    assert_report(&world, goal.task, closer, landing, &[(change, b"Finite change")]);
    world.drain_cut();
    world.restart_same();
    world.until(Until::Ready);
    world.close();
}

#[test]
fn the_same_finite_goal_cannot_end_in_one_step() {
    let (mut world, goal, _) = goal_world(4);
    world.ends.faults_stop(world.env.now);
    world.ends.expect(goal.task, Expect::Ends, Bound { minutes: 10, steps: 1 }).expect("nonzero bound");
    let finding = world.try_tick().expect_err("the assigned goal has not done its work");
    assert!(finding.contains(&format!("engine task {}:", goal.task)), "{finding}");
    assert!(finding.contains("10 minutes and 1 steps"), "{finding}");
}
