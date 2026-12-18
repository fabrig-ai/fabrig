//! A key GitHub refuses leaves the forge unconnected with the reason on its row; pasting the App's own key again
//! connects it and clears the reason.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_refused_key_is_told_on_the_forge_and_a_retry_connects() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let other = d.github_app(account, "other-app");
    let forge = d.paste_a_key_of_another_app(app, other);
    let view = d.forge(forge);
    assert!(!matches!(view.connection, Connection::Connected { .. }), "not connected: {:?}", view.connection);
    let reason = String::from_utf8_lossy(view.ended.as_deref().expect("the row tells why")).into_owned();
    assert_eq!(reason, "GitHub refused the App's id and key (401): check both are the same App's.");
    d.paste_app_again(forge, app);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"acme-app[bot]");
    assert_eq!(view.ended, None, "the reason is cleared");
}
