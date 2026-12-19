//! A goal asks for main's changes at a commit its branch already has: the catch-up ends with no change, in words
//! that name the commit, and nothing is merged, opened or run.
//! A port of `squash_in.rs`'s `a_contained_catch_up_ends_without_a_landing_under_turn`.
//!
//! The port drops the landing rows, the turn way and the count of merge writes. It keeps what a person sees: the
//! catch-up's ending, the goal's branch where it was, no pull and no agent run. The decision itself is a step
//! test of `temper-engine-domain-forge-change` (`a_catch_up_already_contained_ends_with_no_change`).
use temper_engine_kit::{Act, Ask, CallAnswer, TRAIN, Who, catch_up_call, deploy_train};

#[test]
fn a_catch_up_the_goals_branch_already_contains_ends_with_no_change() {
    let mut d = deploy_train();
    d.next(Who::Charter("goal"), Act::Wait);
    let goal = d.work(&TRAIN, Ask::words("Keep the train"));
    d.run_until_quiet();
    let branch = d.branch_of(goal).expect("the goal holds a branch");
    let tip = d.tip(&branch).expect("its branch");
    let main = d.tip(b"main").expect("main");
    assert_eq!(tip, main, "the goal's branch starts at main's tip");
    let answer = d.call_from(goal, catch_up_call("Take main's changes", main));
    let CallAnswer::Delegated(made) = answer else { panic!("the catch-up was asked: {answer:?}") };
    let catch_up = made[0].task;
    let view = d.task(catch_up);
    assert!(view.done, "the catch-up ended done: {view:?}");
    let result = String::from_utf8_lossy(&view.result.expect("its words")).into_owned();
    assert!(result.contains("already contains commit"), "{result}");
    assert_eq!(d.tip(&branch), Some(tip), "the goal's branch did not move");
    assert_eq!(d.tip(b"main"), Some(main), "main did not move");
    assert!(d.pulls().is_empty(), "no pull was opened: {:?}", d.pulls());
    assert!(d.children(catch_up).is_empty(), "no merge job was asked");
    assert_eq!(d.runs(catch_up), 0, "no agent ran");
    d.close();
}
