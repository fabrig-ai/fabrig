//! A change run in the project of an adopted GitHub repository lands in that repository's main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_lands_in_a_github_projects_main() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    d.adopt(forge, "acme/kit");
    let project = d.adopted_project("acme/kit");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words").project(project));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file_in("acme/kit", b"main", b"change.md").as_deref(), Some(b"words".as_slice()));
    let pulls = d.pulls_in("acme/kit");
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert!(pull.merged.is_some(), "the pull merged");
    assert_eq!(d.file(b"main", b"change.md"), None, "the home repository is untouched");
    assert!(d.pulls().is_empty(), "the home repository has no pull");
}
