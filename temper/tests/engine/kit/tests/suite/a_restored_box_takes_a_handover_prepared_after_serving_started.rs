//! A box restored with its records and a sign-in reads its handover again once its reconcile is behind it: a handover
//! its preparation left after serving started is taken over, and the forge connects as its bot.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_restored_box_takes_a_handover_prepared_after_serving_started() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let first = d.forgejo_token(root, "first");
    let forge = d.owned_box_forge_with_sign_in(Some(&first));
    let Connection::Connected { id, login } = d.forge(forge).connection else { panic!("connected before the restart") };
    assert!(!d.handover_present(forge), "the first file is gone");
    let later = d.forgejo_token(root, "later");
    d.handover_prepared_later(forge, &later);
    let reads = d.handover_reads(forge);
    d.restart();
    let view = d.forge(forge);
    assert_eq!(view.connection, Connection::Connected { id, login }, "{:?}", view.ended);
    assert_eq!(d.handover_reads(forge) - reads, 2, "the file is read at the start and again after the reconcile");
    assert!(!d.handover_present(forge), "the file prepared later is taken over and removed");
}
