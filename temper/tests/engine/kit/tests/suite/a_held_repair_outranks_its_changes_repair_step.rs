//! A repair a person holds is what its change's part shows, not the change's own repair step.
//!
//! The port of `parts/attention.rs`'s `a_held_repair_task_outranks_its_changes_repair_step` puts the change in no
//! goal: the hold outranks the repair step wherever the change is.
use temper_engine_kit::{Act, Ask, Attention, CHANGE, Op, Part, Who, deploy};

#[test]
fn a_held_repair_outranks_its_changes_repair_step() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("first.md", "one")]));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    assert_eq!(d.attention(change, Part::Change), Some(Attention::Repairing), "the change is being repaired");
    let [_producer, repair] = d.children(change)[..] else { panic!("a producer and a repair") };
    let owner = d.owner();
    d.try_act_as(owner, Some(1), Op::Stop { task: repair, reason: b"Park the repair".as_slice().into() })
        .expect("the owner stops the repair");
    assert_eq!(d.attention(change, Part::Change), Some(Attention::Held(repair)));
}
