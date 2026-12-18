//! A fake forge's start takes over, reconciles, adopts its seeded repository, and only then connects: the bot it
//! connects as holds write on it. The deployment's own repository takes the forge id 2, so one is seeded: the order of
//! several is the coordinator's step tests'.
use temper_engine_kit::{Connection, Permission, deploy};

#[test]
fn a_fake_forges_seeded_repositories_are_adopted_then_it_connects_and_the_bot_holds_write_on_each() {
    let mut d = deploy();
    let forge = d.fake_forge(&["widget"]);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else {
        panic!("connected: {:?} {:?}", view.connection, view.ended.as_deref().map(String::from_utf8_lossy))
    };
    assert_eq!(login.as_ref(), b"temper");
    assert_eq!(d.forgejo_grant("fake-admin/widget", "temper"), Permission::Write);
    assert!(!d.handover_present(forge), "the file is gone");
}
