//! A goal makes a child goal and a change of its own. While the child still works on its branch, the change
//! lands in the goal's branch, and the child's branch is caught up with it by no agent.
//! A port of `catch_ups.rs`'s `a_sibling_landing_into_the_parent_catches_up_the_childs_branch`.
//!
//! The port drops the catch-up task's words, its job's checkout and merge parents, the catch-up's pull and
//! the budget it reserves. It keeps what a person sees: the child's branch gains the sibling's file with the
//! goal's branch, main gains nothing, and the child's catch-up is a done delegate no agent ran.
use temper_engine_kit::{Act, Ask, CallAnswer, FAMILY, Who, child_goal, deploy_family, own_change};

#[test]
fn a_sibling_landing_in_a_goals_branch_catches_up_its_child_goals_branch() {
    let mut d = deploy_family();
    d.next(Who::Charter("goal"), Act::Call(vec![child_goal("Take part of the goal's work"), own_change("Add a file")]));
    d.next(Who::Charter("goal"), Act::Wait); // the child goal's run
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("sibling.md", "beside")]));
    let goal = d.work(&FAMILY, Ask::words("Build the feature"));
    d.run_until_quiet();
    let made: Vec<u64> = d
        .called()
        .iter()
        .map(|call| match &call.answer {
            CallAnswer::Delegated(made) => made[0].task,
            other => panic!("a delegate was made: {other:?}"),
        })
        .collect();
    let [child, _] = made[..] else { panic!("the goal made a child and a change: {made:?}") };
    let own = d.branch_of(goal).expect("the goal holds a branch");
    let branch = d.branch_of(child).expect("the child holds a branch");
    assert_ne!(own, branch);
    assert_eq!(
        d.file(&own, b"sibling.md").as_deref(),
        Some(b"beside".as_slice()),
        "the sibling landed in the goal's branch"
    );
    assert_eq!(d.file(&branch, b"sibling.md").as_deref(), Some(b"beside".as_slice()), "the child's branch has it too");
    assert_eq!(d.file(b"main", b"sibling.md"), None, "main has nothing yet");
    let kids = d.children(child);
    let [catch_up] = kids.as_slice() else { panic!("the child's one catch-up: {kids:?}") };
    assert!(d.task(*catch_up).done && d.task(*catch_up).recipe.is_none(), "a catch-up of no way, done");
    assert_eq!(d.runs(*catch_up), 0, "no agent caught the child up");
    d.close();
}
