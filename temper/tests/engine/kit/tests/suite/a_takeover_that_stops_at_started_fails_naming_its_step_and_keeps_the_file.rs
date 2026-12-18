//! A handover that is not an admin's stops the takeover the person's set up starts: the row names the step, and the
//! file stays.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn a_takeover_that_stops_at_started_fails_naming_its_step_and_keeps_the_file() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None);
    let plain = d.forgejo_user("plain", false);
    let token = d.forgejo_token(plain, "handover");
    assert_eq!(d.set_up_asked(forge, Some(&token)), SetUpAnswer::SettingUp);
    let Connection::SetUpFailed { why } = d.forge(forge).connection else { panic!("the takeover stopped") };
    assert_eq!(String::from_utf8_lossy(&why), "taking the handover: Admin: NotAdmin");
    assert!(d.handover_present(forge), "a stopped takeover leaves the file where it is");
}
