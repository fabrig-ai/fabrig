//! A goal's change lands in the goal's own branch first: the branch moves on to hold the change's file while main
//! keeps its tip until the goal's landing.
//! A port of `goal_branch.rs`'s `a_change_by_the_goal_into_its_own_branch_lands_there_taking_its_writer_slot`.
//!
//! The port drops the branch's writer slot while the merge is in flight and the merge count: the kit reads the
//! forge's branches as a person sees them. The forge refuses the goal's landing pull, so that the goal's branch
//! can be read between its change and its landing.
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_goals_change_advances_its_branch_while_main_waits_for_the_landing() {
    let mut d = deploy();
    let main = d.tip(b"main").expect("main");
    d.refuse_pulls_at_home();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    let branch = format!("temper/{goal}/g{goal}");
    d.run_until_quiet();
    assert_eq!(d.file(branch.as_bytes(), b"first.md").as_deref(), Some(b"one".as_slice()), "the change landed in g");
    assert_ne!(d.tip(branch.as_bytes()), Some(main), "the change advanced the goal's branch");
    assert_eq!(d.tip(b"main"), Some(main), "main keeps its tip");
    assert_eq!(d.file(b"main", b"first.md"), None, "main has not got the file");
}
