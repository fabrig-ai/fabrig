//! A person pastes an App's key; the forge connects as the App's bot, and once they accept the installation it
//! is theirs and its repositories are listed (protocol/forge/engine.md, 6).
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_pasted_github_app_connects_as_its_bot_and_lists_its_accepted_installations_repositories() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let tools = d.github_repository("acme", "tools");
    let installation = d.install(app, account, &[kit, tools]);
    let forge = d.paste_app(app);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"acme-app[bot]");
    let [(id, shown)] = view.installations.as_slice() else { panic!("one installation: {:?}", view.installations) };
    assert_eq!(*id, installation);
    assert!(shown.stray, "the installation is not accepted yet");
    d.accept(forge, installation);
    let view = d.forge(forge);
    let [(_, shown)] = view.installations.as_slice() else { panic!("one installation: {:?}", view.installations) };
    assert!(!shown.stray, "the installation is accepted");
    assert!(!shown.suspended);
    assert_eq!(d.reachable(forge, installation), [b"kit".as_slice().into(), b"tools".as_slice().into()]);
}
