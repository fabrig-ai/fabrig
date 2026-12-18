//! When GitHub revokes the App's key, the forge stops and names why; its installations' repositories are no longer
//! listed.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_revoked_key_stops_the_forge() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    assert_eq!(d.reachable(forge, installation), [b"kit".as_slice().into()]);
    d.revoke_key(app);
    let view = d.forge(forge);
    let Connection::Stopped { reason } = &view.connection else { panic!("stopped: {:?}", view.connection) };
    assert_eq!(reason.as_ref(), b"KeyRefused");
    assert!(d.reachable(forge, installation).is_empty(), "a stopped forge lists no repository");
}
