//! An App connected read-only is the person's own, shared with others: its webhook is left as GitHub has it, where
//! an App connected as usual has its hook repaired (protocol/setup/github.md, 7).
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_read_only_app_connects_and_leaves_its_hook_as_github_has_it() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let elsewhere = "https://elsewhere.invalid/";
    let usual = d.github_app(account, "usual-app");
    d.set_app_hook(usual, elsewhere);
    d.paste_app(usual);
    assert_ne!(d.app_hook(usual).as_deref(), Some(elsewhere.as_bytes()), "the usual App's hook is repaired");
    let shared = d.github_app(account, "shared-app");
    d.set_app_hook(shared, elsewhere);
    let forge = d.paste_read_only_app(shared);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"shared-app[bot]");
    assert!(view.read_only, "the forge keeps the App's policy");
    assert_eq!(d.app_hook(shared).as_deref(), Some(elsewhere.as_bytes()), "the hook is left as it was");
}
