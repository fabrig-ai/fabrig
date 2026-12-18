//! A box restored with its records and a sign-in whose second read finds no new handover connects, and goes no
//! further.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_restored_box_with_no_new_handover_connects_after_its_second_read() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.owned_box_forge_with_sign_in(Some(&token));
    let Connection::Connected { id, login } = d.forge(forge).connection else { panic!("connected before the restart") };
    let reads = d.handover_reads(forge);
    d.restart();
    let view = d.forge(forge);
    assert_eq!(view.connection, Connection::Connected { id, login }, "{:?}", view.ended);
    assert_eq!(d.handover_reads(forge) - reads, 2, "the file is read at the start and again after the reconcile");
    assert!(!d.handover_present(forge));
}
