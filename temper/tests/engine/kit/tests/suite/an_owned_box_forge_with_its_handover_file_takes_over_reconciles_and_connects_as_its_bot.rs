//! An owned forge of a box finds the admin's token in its handover file: it takes over, reconciles and connects as
//! its bot, and the file is gone.
use temper_engine_kit::{Connection, deploy};

#[test]
fn an_owned_box_forge_with_its_handover_file_takes_over_reconciles_and_connects_as_its_bot() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.owned_box_forge(Some(&token), false);
    let view = d.forge(forge);
    let Connection::Connected { id, login } = &view.connection else {
        panic!("connected: {:?} {:?}", view.connection, view.ended.as_deref().map(String::from_utf8_lossy))
    };
    assert_eq!(login.as_ref(), b"temper");
    assert_ne!(*id, root, "the bot is a user of its own");
    assert!(!d.handover_present(forge), "the file is removed once taken over");
}
