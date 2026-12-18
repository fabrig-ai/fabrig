//! A handover file the kernel refuses to read stops the forge's start, and its row names the file.
use temper_engine_kit::{Connection, LOCAL, deploy};

#[test]
fn an_unreadable_handover_file_stops_the_forge_naming_the_file() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    d.handover_unreadable(LOCAL, 13);
    let forge = d.owned_box_forge(Some(&token));
    let Connection::SetUpFailed { why } = d.forge(forge).connection else { panic!("the start failed") };
    assert_eq!(
        String::from_utf8_lossy(&why),
        "the handover is unreadable: forge 2's admin_token: Kernel(13)",
        "the words name the file"
    );
    assert!(d.handover_present(forge), "an unreadable file is left where it is");
}
