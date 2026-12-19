//! A repair its person cancels holds its change, and the change's part shows the hold the forge keeps, not the
//! change's repair step.
//!
//! The port of `parts/attention.rs`'s `a_forge_hold_stands_for_the_change_tasks_jig_hold` reads the change's part as
//! its page asks for it. The hold's kind and time, and the hold's reach to a goal's and a milestone's part, are
//! rows of the views' attention tests.
use temper_engine_kit::{Act, Ask, Attention, CHANGE, Part, Who, deploy};

#[test]
fn a_cancelled_repair_marks_its_change_held() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("first.md", "one")]));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    let [_producer, repair] = d.children(change)[..] else { panic!("a producer and a repair") };
    assert_eq!(d.attention(change, Part::Change), Some(Attention::Repairing), "the change is being repaired");
    d.cancel(repair);
    d.run_until_quiet();
    assert_eq!(d.attention(change, Part::Change), Some(Attention::ForgeHeld));
}
