//! Merge job stories.

use temper_worker_domain_world::whole::merge::{Case, run};

#[test]
fn a_merge_job_settles_its_conflict_and_pushes_a_merge_with_both_parents() {
    let report = run(1, Case::Settled).expect("world checks");
    assert_eq!(report.pushes, 1);
    assert_eq!(report.tree.get(b"code".as_slice()).expect("settled file"), b"settled\n");
}

#[test]
fn a_merge_job_that_leaves_conflicts_pushes_nothing() {
    assert_eq!(run(2, Case::Left).expect("world checks").pushes, 0);
}

#[test]
fn a_merge_job_that_leaves_a_file_marked_fails_undelivered() {
    assert_eq!(run(3, Case::Marked).expect("world checks").pushes, 0);
}

#[test]
fn merge_job_stories_replay() {
    for case in [Case::Settled, Case::Left, Case::Marked] {
        assert_eq!(run(81, case).expect("world checks"), run(81, case).expect("world checks"));
    }
}

/// The kind only accepts its own hook.
#[test]
fn a_merge_job_refuses_a_non_hook_command_at_start() {
    assert_eq!(run(4, Case::WrongCommand).expect("world checks").pushes, 0);
}
