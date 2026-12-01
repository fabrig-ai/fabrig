use super::*;
use jig_domain_core::test_access;

#[test]
fn starts_only_with_room_for_the_encoded_charter() {
    let (config, mut limits) = crate::tests::fixture_configuration(1);
    let domain = Domain::new(config.clone(), &limits).expect("stock configuration");
    let charter = &config.core.defaults.charters[0];
    let models = core::settings::catalogue::entries(test_access::core(&domain.engine).settings.current());
    let bound = domain.charter_room.encoded_bound(charter, &models).expect("stock charter bound");
    limits.charter_bytes = bound;
    Domain::new(config.clone(), &limits).expect("the bound fits exactly");
    let room = bound - 1;
    limits.charter_bytes = room;
    let failure = jig_protocol_charter::Unfit { charter: charter.number, bound: Some(bound), room };
    assert_eq!(Domain::new(config, &limits).unwrap_err(), StartProblem::CharterRoom(failure));
}
