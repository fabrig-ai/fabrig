//! A person asks for temper's App on GitHub: the manifest's page, GitHub's redirect back with its code, then the
//! App's installation, whose setup URL accepts it.
use temper_engine_kit::{Browser, Connection, deploy};

#[test]
fn a_github_app_made_by_its_manifest_connects_and_its_installation_is_accepted_at_the_setup_url() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let kit = d.github_repository("acme", "kit");
    let forge = d.make_app_by_manifest(account, "acme-app");
    let Connection::Connected { login, .. } = &d.forge(forge).connection else { panic!("the App connected") };
    assert_eq!(login.as_ref(), b"acme-app[bot]");
    let app = d.forge(forge).app.expect("the forge holds its App");
    let state = d.install_link(forge, None);
    let installation = d.install(app, account, &[kit]);
    assert!(d.forge(forge).installations.iter().all(|(_, shown)| shown.stray), "not accepted yet");
    assert_eq!(d.visit_setup(forge, Some(installation), &state), Browser::Connected);
    let view = d.forge(forge);
    let [(id, shown)] = view.installations.as_slice() else { panic!("one installation: {:?}", view.installations) };
    assert!((*id, shown.stray) == (installation, false), "the setup URL accepted the installation");
    assert_eq!(d.reachable(forge, installation), [b"kit".as_slice().into()]);
    assert!(matches!(d.visit_setup(forge, Some(installation), &state), Browser::Ended(_)), "the link is spent");
}
