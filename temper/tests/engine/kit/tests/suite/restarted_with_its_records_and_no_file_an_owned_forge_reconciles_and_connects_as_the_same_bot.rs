//! An owned forge that took over, restarted with the records it kept and no handover file, reconciles from them and
//! connects as the bot it had.
use temper_engine_kit::{Connection, deploy};

#[test]
fn restarted_with_its_records_and_no_file_an_owned_forge_reconciles_and_connects_as_the_same_bot() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.owned_box_forge(Some(&token), false);
    let Connection::Connected { id, login } = d.forge(forge).connection else { panic!("connected before the restart") };
    assert!(!d.handover_present(forge), "the file is gone");
    d.restart();
    let view = d.forge(forge);
    assert_eq!(view.connection, Connection::Connected { id, login }, "{:?}", view.ended);
    assert!(!d.handover_present(forge), "no file came back");
}
