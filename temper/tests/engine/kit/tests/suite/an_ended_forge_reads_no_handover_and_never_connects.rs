//! A forge whose end is kept has no box to start: the handover its preparation left is neither read nor taken.
use temper_engine_kit::{Connection, deploy};

#[test]
fn an_ended_forge_reads_no_handover_and_never_connects() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "handover");
    let forge = d.ended_box_forge(&token);
    assert_eq!(d.handover_reads(forge), 0, "no read of an ended forge's file");
    let connection = d.connection_of(forge);
    assert!(!matches!(connection, Some(Connection::Connected { .. })), "never connected: {connection:?}");
    assert!(d.handover_present(forge), "the file stays where it is, never taken over");
}
