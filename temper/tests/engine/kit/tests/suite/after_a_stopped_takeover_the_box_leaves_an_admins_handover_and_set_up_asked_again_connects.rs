//! A takeover that stopped at started leaves the forge set up failed; once the box's preparation leaves an admin's
//! handover and the person asks again, it is taken over, the forge connects, and the file is gone.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn after_a_stopped_takeover_the_box_leaves_an_admins_handover_and_set_up_asked_again_connects() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    let plain = d.forgejo_user("plain", false);
    let not_admin = d.forgejo_token(plain, "handover");
    assert_eq!(d.set_up_asked(forge, Some(&not_admin)), SetUpAnswer::SettingUp);
    assert!(matches!(d.forge(forge).connection, Connection::SetUpFailed { .. }), "the first takeover stopped");
    assert!(d.handover_present(forge), "a stopped takeover leaves the file where it is");
    let admin = d.forgejo_user("box-admin", true);
    let token = d.forgejo_token(admin, "admin-handover");
    assert_eq!(d.set_up_asked(forge, Some(&token)), SetUpAnswer::SettingUp);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else {
        panic!("connected: {:?} {:?}", view.connection, view.ended.as_deref().map(String::from_utf8_lossy))
    };
    assert_eq!(login.as_ref(), b"temper");
    assert!(!d.handover_present(forge), "the file is removed once taken over");
}
