//! A box whose setup file names no sign-in reads its handover once: after its reconcile the forge connects.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_box_with_no_sign_in_reads_its_handover_once() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.owned_box_forge(Some(&token), false);
    let Connection::Connected { id, login } = d.forge(forge).connection else { panic!("connected before the restart") };
    let reads = d.handover_reads(forge);
    d.restart();
    let view = d.forge(forge);
    assert_eq!(view.connection, Connection::Connected { id, login }, "{:?}", view.ended);
    assert_eq!(d.handover_reads(forge) - reads, 1, "the file is read once");
}
