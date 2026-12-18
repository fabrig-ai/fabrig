//! A set up asked with no handover file reconciles from the admin token the forge kept; when that token is refused, the
//! row names the stop.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn a_missing_file_at_started_reconciles_the_kept_token_and_names_the_stop() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.owned_box_forge(Some(&token));
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }), "connected first");
    d.revoke(&token);
    d.restart();
    assert_eq!(d.set_up_asked(forge, None), SetUpAnswer::SettingUp);
    let Connection::SetUpFailed { why } = d.forge(forge).connection else { panic!("the reconcile stopped") };
    assert_eq!(String::from_utf8_lossy(&why), "reconciling: Admin: Refused(401)");
    assert!(!d.handover_present(forge));
}
