//! While the installation of a GitHub project's repository is suspended, its change does not land and shows held;
//! once the installation is unsuspended and its person releases the hold, it lands.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, InstallationChange, deploy};

#[test]
fn a_github_projects_change_holds_while_its_installation_is_suspended() {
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
    d.run_until("the pull is open", |d| !d.pulls_in("acme/kit").is_empty());
    d.installation_changed(installation, InstallationChange::Suspended);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(!matches!(view.phase, PhaseLine::Ended), "the change did not end: {:?}", view.phase);
    assert_eq!(d.file_in("acme/kit", b"main", b"change.md"), None, "nothing landed");
    assert!(view.hold.is_some(), "the change shows held: {:?}", view.phase);
    d.installation_changed(installation, InstallationChange::Unsuspended);
    d.release(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file_in("acme/kit", b"main", b"change.md").as_deref(), Some(b"words".as_slice()));
}
