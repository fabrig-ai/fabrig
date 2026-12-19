//! A restart that finds a handover takes it over, whatever the admin record it kept: the record of the same admin or
//! of another one is replaced, and the forge connects as its bot.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_present_handover_is_taken_even_when_an_admin_record_is_kept_and_even_when_it_differs() {
    for differs in [false, true] {
        let mut d = deploy();
        let root = d.forgejo_user("root", true);
        let kept = d.forgejo_token(root, "kept");
        let forge = d.owned_box_forge(Some(&kept), false);
        let Connection::Connected { id, login } = d.forge(forge).connection else { panic!("connected first") };
        let handover = if differs {
            let other = d.forgejo_user("other-admin", true);
            d.forgejo_token(other, "other")
        } else {
            d.forgejo_token(root, "again")
        };
        d.handover_left(forge, &handover, false);
        d.restart();
        let view = d.forge(forge);
        assert_eq!(view.connection, Connection::Connected { id, login }, "differs {differs}: {:?}", view.ended);
        assert!(!d.handover_present(forge), "differs {differs}: the handover is taken over and removed");
    }
}
