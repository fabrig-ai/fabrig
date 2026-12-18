//! A card a goal puts to its person names the goal and the milestone it is below.
//!
//! The port of `parts/need.rs`'s `a_goals_need_names_itself_below_its_requesting_milestone` goes through the
//! card of a goal's dependency question and reads the card's names where the original read the goal's own need; it drops
//! the restart that made the original read no store load, which the delegate's need test keeps.
use temper_engine_kit::{Act, Ask, GOAL, MILESTONE, Who, deploy};

#[test]
fn a_need_names_its_goal_and_milestone() {
    let mut d = deploy();
    let milestone = d.work(&MILESTONE, Ask::words("Store shape"));
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one").into(milestone));
    d.next(Who::Charter("implementer"), Act::Ask("Can I add crc32fast?"));
    d.next(
        Who::Charter("goal"),
        Act::Decide { kind: "dependency", question: "Add crc32fast?", options: &["Write our own", "Add crc32fast"] },
    );
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    let names = d.need_names(need);
    let below = names.milestone.map(|named| (named.task, named.title));
    assert_eq!(below, Some((milestone, b"Store shape".as_slice().into())));
    assert_eq!(names.goal.as_ref().map(|named| named.task), Some(goal));
    assert_eq!(names.requester.map(|named| named.task), Some(goal), "the goal asks its person");
}
