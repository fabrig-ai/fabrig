//! A managed forge kept before, restarted with no admin record to reconcile from, shows not connected: its admin
//! connects it again.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_managed_forge_restarted_without_an_admin_record_shows_not_connected() {
    let mut d = deploy();
    let forge = d.managed_forge_restarted();
    let view = d.forge(forge);
    assert_eq!(view.connection, Connection::NotConnected);
    assert_eq!(view.ended, None);
    assert_eq!(view.stop, None);
}
