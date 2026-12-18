//! A handover file the kernel refuses to remove stops the forge's start after its takeover, and its row names the
//! file and the errno.
use temper_engine_kit::{Connection, LOCAL, deploy};

#[test]
fn a_removal_that_fails_stops_the_forge_naming_the_errno() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    d.handover_removal_fails(LOCAL, 30);
    let forge = d.owned_box_forge(Some(&token));
    let Connection::SetUpFailed { why } = d.forge(forge).connection else { panic!("the start failed") };
    assert_eq!(String::from_utf8_lossy(&why), "removing the handover: forge 2's admin_token: errno 30");
    assert!(d.handover_present(forge), "the file stays");
}
