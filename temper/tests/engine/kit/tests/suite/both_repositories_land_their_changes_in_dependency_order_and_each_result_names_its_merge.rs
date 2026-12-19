//! A change in a project's second repository that waits for a change in its home one lands after it, and each
//! change's result names its own repository.
//! A port of `early_start::cross_repository`'s two tests that the pair lands its reviewed heads in dependency order
//! and that each result names its repository's merge.
//!
//! The port reads what a person reads: the pull each repository holds and the file its main ends with. It leaves
//! the world's observation log of the forge's merges and statuses (a merged head's last status) and each result's
//! merge commit to the change step's own tests.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy_with};

const KIT: &str = "org/repo";
const APP: &str = "org/lib";

#[test]
fn both_repositories_land_their_changes_in_dependency_order_and_each_result_names_its_merge() {
    let mut d = deploy_with(|limits| limits.across = true);
    d.adopt_library();
    let kit = d.work_in(KIT, &CHANGE, Ask::words("Fix kit").file("kit.md", "kit"));
    d.next(Who::Task(kit), Act::PushChecked);
    d.next(Who::Task(kit), Act::Wait);
    let app = d.work_in(APP, &CHANGE, Ask::words("Repin app").file("pin.md", "pin").after(&[kit]));
    d.run_until_quiet();
    let pulls = d.pulls_in(APP);
    let [early] = pulls.as_slice() else { panic!("the repin's pull is open beside its dependency's work: {pulls:?}") };
    assert!(early.merged.is_none(), "the repin waits for its dependency to land: {early:?}");
    assert!(!d.task(kit).done && !d.task(app).done);
    assert_eq!(d.file_in(KIT, b"main", b"kit.md"), None);
    assert_eq!(d.file_in(APP, b"main", b"pin.md"), None);
    d.go_on(kit);
    d.run_until_quiet();
    for task in [kit, app] {
        assert!(d.task(task).done, "change {task} ended done: {:?}", d.task(task).result);
    }
    assert_eq!(d.file_in(KIT, b"main", b"kit.md").as_deref(), Some(b"kit".as_slice()));
    assert_eq!(d.file_in(APP, b"main", b"pin.md").as_deref(), Some(b"pin".as_slice()));
    assert_eq!(d.file_in(KIT, b"main", b"pin.md"), None, "the repin lands in its own repository only");
    assert_eq!(d.file_in(APP, b"main", b"kit.md"), None, "the kit lands in its own repository only");
    let merged = |repository, task| {
        let branch = d.branch_of(task).expect("the change has a branch");
        let pulls = d.pulls_in(repository);
        let [pull] = pulls.as_slice() else { panic!("{repository} holds the change's pull alone: {pulls:?}") };
        assert_eq!(pull.head.as_ref(), branch.as_ref());
        pull.merged.unwrap_or_else(|| panic!("{repository}'s pull is merged: {pull:?}"))
    };
    let (dependency, dependent) = (merged(KIT, kit), merged(APP, app));
    assert!(dependency < dependent, "the dependency merged first: {dependency:?} then {dependent:?}");
    for (task, repository) in [(kit, KIT), (app, APP)] {
        let result = d.task(task).result.expect("the change has a result");
        let text = String::from_utf8_lossy(&result);
        assert!(text.contains(repository), "{task}'s result names its repository {repository}: {text}");
    }
}
