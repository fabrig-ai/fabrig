//! Suspending an accepted installation shows on the forge's row, and its repositories are no longer listed.
use temper_engine_kit::deploy;

#[test]
fn a_suspended_installation_shows_suspended_and_its_repositories_are_not_listed() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    assert_eq!(d.reachable(forge, installation), [b"kit".as_slice().into()]);
    d.suspend(installation);
    let view = d.forge(forge);
    let [(id, shown)] = view.installations.as_slice() else { panic!("one installation: {:?}", view.installations) };
    assert_eq!(*id, installation);
    assert!(shown.suspended, "the installation is suspended");
    assert!(d.reachable(forge, installation).is_empty(), "no repository of a suspended installation is listed");
}
