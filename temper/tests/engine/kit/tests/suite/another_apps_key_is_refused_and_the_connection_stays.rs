//! Replacing a connected App's key by another App's is refused; the forge stays connected as it was and its row
//! says why.
use temper_engine_kit::{Connection, deploy};

#[test]
fn another_apps_key_is_refused_and_the_connection_stays() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let other = d.github_app(account, "other-app");
    let forge = d.paste_app(app);
    let before = d.forge(forge).connection;
    d.replace_key(forge, other);
    let view = d.forge(forge);
    assert_eq!(view.connection, before);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"acme-app[bot]");
    let reason = String::from_utf8_lossy(view.ended.as_deref().expect("the row tells why")).into_owned();
    assert_eq!(reason, "GitHub refused the App's id and key (401): check both are the same App's.");
}
