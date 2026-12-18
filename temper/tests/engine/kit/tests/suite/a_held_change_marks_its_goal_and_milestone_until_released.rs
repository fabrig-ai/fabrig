//! A person's hold on a change reaches the parts of its goal and milestone; released, none of them shows it.
//!
//! The port of `parts/attention.rs`'s `a_jig_hold_reaches_its_change_goal_and_milestone_parts` drops the watches
//! and their deliveries: the kit reads each part as its page asks for it.
use temper_engine_kit::{Act, Ask, Attention, GOAL, MILESTONE, Op, Part, Who, deploy};

#[test]
fn a_held_change_marks_its_goal_and_milestone_until_released() {
    let mut d = deploy();
    let milestone = d.work(&MILESTONE, Ask::words("Watch the fix"));
    let goal = d.work(&GOAL, Ask::words("Land the fix").file("fix.md", "one").into(milestone));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let [change] = d.children(goal)[..] else { panic!("one change: {:?}", d.children(goal)) };
    let owner = d.owner();
    let stop = Op::Stop { task: change, reason: b"Park the fix".as_slice().into() };
    d.try_act_as(owner, Some(1), stop).expect("the owner stops the change");
    let shown = [(change, Part::Change), (goal, Part::Goal), (milestone, Part::Milestone)];
    for (task, part) in shown {
        assert_eq!(d.attention(task, part), Some(Attention::Held(change)), "{part:?}");
    }
    d.release(change);
    for (task, part) in shown {
        assert_eq!(d.attention(task, part), None, "{part:?}");
    }
}
