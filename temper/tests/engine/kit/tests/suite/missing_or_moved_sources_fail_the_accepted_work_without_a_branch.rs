//! Work handed a branch that was never pushed, or has moved since the person named its commit, fails in words that
//! say so, and the engine makes no branch of its own for it.
//!
//! A port of `work/copies/branches.rs`'s `missing_and_moved_sources_fail_admitted_work_without_making_a_branch`.
//! The port drops the goal and the gathering the original hands the branch to, the writes' log and the person's
//! branch holds: it hands the stock `land` way the branch, reads the failure on the task's page, and looks at the
//! forge for a branch made for it and at the person's branch left where it was.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, LAND, deploy};

#[test]
fn missing_or_moved_sources_fail_the_accepted_work_without_a_branch() {
    let mut d = deploy();
    let requested = d.hand_in(b"person-edit", "edit.md", "The person's edit");
    let moved = d.push(b"person-edit", "more.md", "Moved before taking");
    let missing = d.work(&LAND, Ask::words("Land the missing branch").from(b"not-pushed", None));
    let stale = d.work(&LAND, Ask::words("Land the moved branch").from(b"person-edit", Some(requested)));
    d.run_until_quiet();
    for (task, words) in [(missing, "not-pushed is not in org/repo"), (stale, "person-edit is at")] {
        let view = d.task(task);
        assert!(matches!(view.phase, PhaseLine::Ended) && !view.done, "the work ended failed: {:?}", view.phase);
        let result = String::from_utf8_lossy(&view.result.expect("the failure's words")).into_owned();
        assert!(result.contains(words), "the failure names the source: {result}");
        let own = format!("temper/{task}/g{task}");
        assert_eq!(d.tip(own.as_bytes()), None, "no branch was made for the failed work");
    }
    assert_eq!(d.tip(b"not-pushed"), None, "the missing branch is still missing");
    assert_eq!(d.tip(b"person-edit"), Some(moved), "the person's branch stays where they left it");
    assert_eq!(d.file(b"main", b"edit.md"), None, "nothing landed");
    d.close();
}
