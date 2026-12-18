//! Replacing a connected App's key reconnects it as the same bot, and its accepted installation stays accepted.
use temper_engine_kit::{Connection, deploy};

#[test]
fn replacing_the_key_of_a_connected_app_reconnects_it_with_its_installations() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    d.replace_key(forge, app);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"acme-app[bot]");
    assert_eq!(view.ended, None);
    let [(id, shown)] = view.installations.as_slice() else { panic!("one installation: {:?}", view.installations) };
    assert_eq!(*id, installation);
    assert!(!shown.stray && !shown.suspended, "the installation is still accepted");
    assert_eq!(d.reachable(forge, installation), [b"kit".as_slice().into()]);
}
