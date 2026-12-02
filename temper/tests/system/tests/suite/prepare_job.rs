//! A prepare job's hook outcome crosses from the worker into the engine's turn landing.
use temper_engine_domain_forge::{
    commit_text,
    history::{What, With},
};
use temper_engine_domain_forge_landing::{HooksLeft, Leave};
use temper_system_world::composed::{
    World,
    prepare_job::{MergeExit, PreparedRound},
};
use temper_worker_checkout_world::translate::commit;

#[test]
fn a_prepare_hook_settles_a_member_in_its_round() {
    let report = World::prepare_job(927, MergeExit::Settled).run_prepare_job();
    check_hook_request(&report);
    let [first, second] = &report.members;
    assert_eq!(first.round, second.round);
    assert!(first.round.is_some());
    assert_eq!([first.left, second.left], [None, None]);
    assert!(first.settled.is_none(), "the first member merged cleanly");
    let prefix = report.prefixes[1].as_ref().expect("second prefix pushed");
    assert_eq!(second.candidate, Some(commit(prefix.commit).raw()));
    assert_eq!(
        prefix.parents.map(|parent| parent.map(|id| commit(id).raw())),
        [Some(commit(first_prefix(&report)).raw()), second.head]
    );
    assert_eq!(prefix.file.as_deref(), Some(b"settled\n".as_slice()));
    let settled = second.settled.as_ref().expect("the engine kept the settlement");
    assert!(settled.earlier);
    assert_eq!(settled.count, 1);
    assert_eq!(settled.files.as_ref(), [b"FILE".as_slice().into()]);
    assert!(!settled.cut);
    assert_eq!(conflict_history(&report), [&What::Settled { with: With::Earlier, files: 1 }]);
}

#[test]
fn a_prepare_hook_leaves_a_conflict_with_an_earlier_member() {
    let report = World::prepare_job(927, MergeExit::Left).run_prepare_job();
    check_hook_request(&report);
    let [first, second] = &report.members;
    assert!(first.left.is_none());
    assert_eq!(second.left, Some(Leave::EarlierConflict));
    assert!(second.settled.is_none());
    assert!(report.prefixes[1].is_none(), "no prefix for a member left in conflict");
    let words = core::str::from_utf8(&report.words).expect("landing report text");
    let leave = format!("org/repo change {} left: conflict with an earlier member: FILE", second.change);
    assert!(words.lines().any(|line| line == leave), "{words}");
    let history = conflict_history(&report);
    assert!(
        matches!(history.as_slice(), [What::Conflict { with: With::Earlier, left: Some(HooksLeft::Left), .. }]),
        "{history:?}"
    );
}

fn first_prefix(report: &PreparedRound) -> u64 {
    let prefix = report.prefixes[0].as_ref().expect("first prefix pushed").commit;
    assert_eq!(report.members[0].candidate, Some(commit(prefix).raw()));
    prefix
}

fn check_hook_request(report: &PreparedRound) {
    let head = report.members[1].head.expect("second producer's head");
    let hex = |commit| String::from_utf8(commit_text(&commit).into_vec()).expect("commit hex");
    assert_eq!(
        report.request,
        serde_json::json!({"version":1,"head":hex(head),"base":hex(commit(first_prefix(report)).raw())})
    );
}

fn conflict_history(report: &PreparedRound) -> Vec<&What> {
    report.history.iter().filter(|what| matches!(what, What::Settled { .. } | What::Conflict { .. })).collect()
}
