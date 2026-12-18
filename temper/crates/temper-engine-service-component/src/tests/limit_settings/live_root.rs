//! The root's live takes (temper/docs/design/protocol/configuration/limit-settings.md, 5.2).
use super::{admission, fixtures, item};
use jig_domain_core::settings::Override;
use skein_lib::Queue;

const RERUNS: &[u8] = b"checkout.rerun_processes";
// The stock checkout permits four processes. Exercise one on either side.
const LOWER_RERUNS: u32 = 3;
const HIGHER_RERUNS: u32 = 5;

fn commit(service: &mut crate::Service, values: Box<[Override]>) -> &crate::Engine {
    let engine = service.engine.as_mut().unwrap();
    let against = engine.domain.settings_revision();
    engine.step(admission::party(Box::new([admission::temper(values)]), false, against));
    fixtures::settle_root(service, &mut Queue::uncapped());
    service.engine.as_ref().unwrap()
}

fn assert_root_limits(engine: &crate::Engine, expected: &temper_engine_domain::Limits) {
    let state = engine.limits_in_force().unwrap();
    assert_eq!(&state.in_force.root, expected);
    assert_eq!(&engine.env.limits, expected);
    assert_eq!(engine.domain.inspection_limits(), expected);
    assert_eq!(engine.domain.forge().inspection_limits(), &expected.forge);
}

#[test]
fn a_rerun_process_change_alone_reaches_the_root() {
    let mut service = admission::owned_with_held(false);
    let mut expected = service.engine.as_ref().unwrap().env.limits;
    for value in [HIGHER_RERUNS, LOWER_RERUNS] {
        expected.rerun_processes = value;
        expected.forge.rerun_processes = value;
        let engine = commit(&mut service, Box::new([item(RERUNS, u64::from(value))]));
        assert_root_limits(engine, &expected);
    }
}
