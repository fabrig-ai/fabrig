//! A goal in a home that lands into a branch other than main lands both of its changes there, whole, by a pull
//! request into that branch, and its report says so; main is untouched.
//!
//! A port of `goal_closes.rs`'s `a_goal_lands_its_changes_into_its_branch_then_into_the_adopted_landing`. The port
//! drops the goal branch's start at the landing's tip, the changes' bases and the landing task's rows: it reads the
//! branches of the repository, the pull request and the goal's result.
use temper_engine_kit::{Ask, GOAL, deploy_staged};

#[test]
fn a_goal_lands_its_changes_into_the_branch_its_home_adopted() {
    let mut d = deploy_staged();
    let main = d.tip(b"main");
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"staging", b"first.md").as_deref(), Some(b"one".as_slice()), "the first file landed");
    assert_eq!(d.file(b"staging", b"second.md").as_deref(), Some(b"two".as_slice()), "the second file landed");
    assert_eq!(d.tip(b"main"), main, "main did not move");
    let pulls = d.pulls();
    let [pull] = pulls.iter().filter(|pull| pull.base.as_ref() == b"staging").collect::<Vec<_>>()[..] else {
        panic!("one pull into the landing branch: {pulls:?}")
    };
    assert!(pull.merged.is_some(), "the pull merged");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(
        result.contains(&format!("The landing: pull request #{}, merged into staging as ", pull.number)),
        "{result}"
    );
}
