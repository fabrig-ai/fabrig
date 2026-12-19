//! An owned forge that waited for its set up takes the handover its box's preparation left when the person asks, and
//! connects as its bot; the file is gone.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn an_asked_forge_takes_its_handover_at_started_and_connects() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    assert_eq!(d.forge(forge).connection, Connection::NotSetUp);
    let admin = d.forgejo_user("box-admin", true);
    let token = d.forgejo_token(admin, "handover");
    assert_eq!(d.set_up_asked(forge, Some(&token)), SetUpAnswer::SettingUp);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else {
        panic!("connected: {:?} {:?}", view.connection, view.ended.as_deref().map(String::from_utf8_lossy))
    };
    assert_eq!(login.as_ref(), b"temper");
    assert!(!d.handover_present(forge), "the file is removed once taken over");
}
