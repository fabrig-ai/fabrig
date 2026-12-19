//! Close job stories.

use temper_worker_domain_world::whole::close::{Case, run};

#[test]
fn a_close_job_commits_what_its_command_changed_and_pushes_it_with_one_parent() {
    let report = run(1, Case::Changed).expect("world checks");
    assert_eq!(report.pushes, 1);
    assert_eq!(report.tree.get(b"docs/a.status.md".as_slice()).expect("settled status"), b"settled\n");
}

#[test]
fn a_close_job_that_changed_nothing_finishes_without_a_push() {
    let report = run(2, Case::Unchanged).expect("world checks");
    assert_eq!(report.pushes, 0);
    assert_eq!(report.tree.get(b"docs/a.status.md".as_slice()).expect("unchanged status"), b"in flight\n");
}

#[test]
fn a_close_job_that_fails_pushes_nothing() {
    assert_eq!(run(3, Case::Failed).expect("world checks").pushes, 0);
}

#[test]
fn close_job_stories_replay() {
    for case in [Case::Changed, Case::Unchanged, Case::Failed] {
        assert_eq!(run(81, case).expect("world checks"), run(81, case).expect("world checks"));
    }
}

/// The kind only accepts its own hook.
#[test]
fn a_close_job_refuses_a_non_hook_command_at_start() {
    assert_eq!(run(4, Case::WrongCommand).expect("world checks").pushes, 0);
}
